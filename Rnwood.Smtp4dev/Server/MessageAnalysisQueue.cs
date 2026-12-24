using System;
using System.Collections.Concurrent;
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
        private readonly Channel<Guid> channel = Channel.CreateUnbounded<Guid>(
            new UnboundedChannelOptions { SingleReader = false, SingleWriter = false });
        private readonly ConcurrentDictionary<Guid, byte> pending = new ConcurrentDictionary<Guid, byte>();
        private readonly ConcurrentDictionary<Guid, byte> rerunRequested = new ConcurrentDictionary<Guid, byte>();

        public bool Enqueue(Guid messageId, bool forceRerun = false)
        {
            if (!pending.TryAdd(messageId, 0))
            {
                if (forceRerun)
                {
                    rerunRequested[messageId] = 0;
                    return true;
                }

                return false;
            }

            if (!channel.Writer.TryWrite(messageId))
            {
                pending.TryRemove(messageId, out _);
                rerunRequested.TryRemove(messageId, out _);
                return false;
            }

            return true;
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
            if (rerunRequested.TryRemove(messageId, out _))
            {
                return true;
            }

            pending.TryRemove(messageId, out _);
            return false;
        }
    }
}
