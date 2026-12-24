using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Channels;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// In-process queue of message IDs waiting for analysis. A message ID is only queued once
    /// until its current analysis job finishes.
    /// </summary>
    public class MessageAnalysisQueue
    {
        private readonly Channel<Guid> channel = Channel.CreateUnbounded<Guid>(
            new UnboundedChannelOptions { SingleReader = false, SingleWriter = false });
        private readonly ConcurrentDictionary<Guid, byte> pending = new ConcurrentDictionary<Guid, byte>();

        public bool Enqueue(Guid messageId)
        {
            if (!pending.TryAdd(messageId, 0))
            {
                return false;
            }

            if (!channel.Writer.TryWrite(messageId))
            {
                pending.TryRemove(messageId, out _);
                return false;
            }

            return true;
        }

        public IAsyncEnumerable<Guid> ReadAllAsync(CancellationToken cancellationToken = default)
        {
            return channel.Reader.ReadAllAsync(cancellationToken);
        }

        public void MarkCompleted(Guid messageId)
        {
            pending.TryRemove(messageId, out _);
        }
    }
}
