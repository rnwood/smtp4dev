using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Channels;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// In-process queue of message IDs waiting for analysis. A message ID is only queued once
    /// until its current analysis job finishes; a forced re-analysis requested while a job is
    /// already queued/running is scheduled to run immediately after that job completes.
    /// </summary>
    public class MessageAnalysisQueue
    {
        private readonly object sync = new object();
        private readonly Channel<Guid> channel = Channel.CreateUnbounded<Guid>(
            new UnboundedChannelOptions { SingleReader = false, SingleWriter = false });
        private readonly HashSet<Guid> pending = new HashSet<Guid>();
        private readonly HashSet<Guid> rerunRequested = new HashSet<Guid>();

        public bool Enqueue(Guid messageId, bool forceRerun = false)
        {
            lock (sync)
            {
                if (pending.Contains(messageId))
                {
                    if (forceRerun)
                    {
                        rerunRequested.Add(messageId);
                        return true;
                    }

                    return false;
                }

                if (!channel.Writer.TryWrite(messageId))
                {
                    return false;
                }

                pending.Add(messageId);
                return true;
            }
        }

        public IAsyncEnumerable<Guid> ReadAllAsync(CancellationToken cancellationToken = default)
        {
            return channel.Reader.ReadAllAsync(cancellationToken);
        }

        /// <summary>
        /// Marks the current job complete. Returns true when another run was requested while the
        /// job was in flight; the caller should run the same message again without dequeuing it.
        /// </summary>
        public bool MarkCompleted(Guid messageId)
        {
            lock (sync)
            {
                if (rerunRequested.Remove(messageId))
                {
                    return true;
                }

                pending.Remove(messageId);
                return false;
            }
        }
    }
}
