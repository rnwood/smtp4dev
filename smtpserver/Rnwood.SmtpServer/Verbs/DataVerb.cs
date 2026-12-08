// <copyright file="DataVerb.cs" company="Rnwood.SmtpServer project contributors">
// Copyright (c) Rnwood.SmtpServer project contributors. All rights reserved.
// Licensed under the BSD license. See LICENSE.md file in the project root for full license information.
// </copyright>

using System.IO;
using System.Linq;
using System.Threading.Tasks;

namespace Rnwood.SmtpServer.Verbs;

/// <summary>
///     Defines the <see cref="DataVerb" />.
/// </summary>
public class DataVerb : IVerb
{
    private readonly byte[] CRLF_BYTES = "\r\n"u8.ToArray();

    /// <inheritdoc />
    public virtual async Task Process(IConnection connection, SmtpCommand command)
    {
        if (connection.CurrentMessage == null)
        {
            await connection.WriteResponse(new SmtpResponse(
                StandardSmtpResponseCode.BadSequenceOfCommands,
                "Bad sequence of commands")).ConfigureAwait(false);
            return;
        }

        // Reset bare line feed tracking for this message
        connection.CurrentMessage.HasBareLineFeed = false;

        connection.CurrentMessage.SecureConnection = connection.Session.SecureConnection;

        long? maxMessageSize =
            await connection.Server.Options.GetMaximumMessageSize(connection).ConfigureAwait(false);
        bool shouldValidateMessageSize = maxMessageSize.HasValue && maxMessageSize > 0;

        await connection.WriteResponse(new SmtpResponse(
            StandardSmtpResponseCode.StartMailInputEndWithDot,
            "End message with period")).ConfigureAwait(false);
        await connection.Session.AppendLineToSessionLog("[message data omitted]").ConfigureAwait(false);

        long messageSize = 0;
        bool messageSizeExceeded = false;

        try
        {
            using (Stream messageStream = await connection.CurrentMessage.WriteData().ConfigureAwait(false))
            {
                bool firstLine = true;

                do
                {
                    byte[] data = await connection.ReadLineBytes().ConfigureAwait(false);

                    if (!"."u8.ToArray().SequenceEqual(data))
                    {
                        data = ProcessLine(data);

                        // Check for bare line feed
                        if (connection.LastLineHadBareLineFeed)
                        {
                            connection.CurrentMessage.HasBareLineFeed = true;
                        }

                        long additionalSize = data.LongLength + (firstLine ? 0 : CRLF_BYTES.Length);
                        if (shouldValidateMessageSize && additionalSize > maxMessageSize.Value - messageSize)
                        {
                            messageSizeExceeded = true;
                            break;
                        }

                        if (!firstLine)
                        {
                            messageSize += CRLF_BYTES.Length;
                            messageStream.Write(CRLF_BYTES, 0, CRLF_BYTES.Length);
                        }

                        messageSize += data.Length;
                        messageStream.Write(data, 0, data.Length);
                    }
                    else
                    {
                        break;
                    }

                    firstLine = false;
                } while (true);

                if (!messageSizeExceeded)
                {
                    await messageStream.FlushAsync().ConfigureAwait(false);
                }
            }
        }
        catch (ConnectionUnexpectedlyClosedException)
        {
            await connection.AbortMessage().ConfigureAwait(false);
            throw;
        }

        if (messageSizeExceeded)
        {
            await connection.AbortMessage().ConfigureAwait(false);
            try
            {
                await connection.WriteResponse(
                    new SmtpResponse(
                        StandardSmtpResponseCode.ExceededStorageAllocation,
                        "Message exceeds fixed size limit")).ConfigureAwait(false);
            }
            finally
            {
                await connection.CloseConnection().ConfigureAwait(false);
            }

            return;
        }

        try
        {
            await connection.Server.Options.OnMessageCompleted(connection).ConfigureAwait(false);
            await connection.WriteResponse(new SmtpResponse(StandardSmtpResponseCode.OK, "Mail accepted"))
                .ConfigureAwait(false);
            await connection.CommitMessage().ConfigureAwait(false);
        }
        catch (SmtpServerException ex)
        {
            await connection.AbortMessage().ConfigureAwait(false);
            await connection.WriteResponse(ex.SmtpResponse);
        }
        catch
        {
            await connection.AbortMessage().ConfigureAwait(false);
            throw;
        }

    }

    /// <summary>
    ///     Processes a line of data from the client removing the escaping of the special end of message character.
    /// </summary>
    /// <param name="data">The line.</param>
    /// <returns>The line of data without escaping of the . character.</returns>
    protected virtual byte[] ProcessLine(byte[] data)
    {
        // Remove escaping of end of message character
        if (data.Length > 0 && data[0] == '.')
        {
            return data.Skip(1).ToArray();
        }

        return data;
    }
}
