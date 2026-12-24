using System;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Microsoft.Extensions.Logging;
using Rnwood.Smtp4dev.ApiModel;
using Rnwood.Smtp4dev.Data;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// Processes queued message analysis jobs and backfills messages that have not been analysed yet.
    /// </summary>
    public class MessageAnalysisWorker : BackgroundService
    {
        private readonly MessageAnalysisQueue queue;
        private readonly IServiceScopeFactory scopeFactory;
        private readonly ILogger<MessageAnalysisWorker> logger;

        public MessageAnalysisWorker(MessageAnalysisQueue queue, IServiceScopeFactory scopeFactory, ILogger<MessageAnalysisWorker> logger)
        {
            this.queue = queue;
            this.scopeFactory = scopeFactory;
            this.logger = logger;
        }

        protected override async Task ExecuteAsync(CancellationToken stoppingToken)
        {
            _ = Task.Run(() => BackfillAsync(stoppingToken), stoppingToken);

            int workerCount = Math.Clamp(Environment.ProcessorCount, 1, 4);
            var workers = Enumerable.Range(0, workerCount).Select(_ => ProcessQueueAsync(stoppingToken));
            await Task.WhenAll(workers).ConfigureAwait(false);
        }

        private async Task ProcessQueueAsync(CancellationToken stoppingToken)
        {
            try
            {
                await foreach (var messageId in queue.ReadAllAsync(stoppingToken).ConfigureAwait(false))
                {
                    bool rerun;
                    do
                    {
                        rerun = false;
                        try
                        {
                            using var scope = scopeFactory.CreateScope();
                            var service = scope.ServiceProvider.GetRequiredService<MessageAnalysisService>();
                            await service.AnalyzeAndSaveAsync(messageId, stoppingToken).ConfigureAwait(false);
                        }
                        catch (OperationCanceledException) when (stoppingToken.IsCancellationRequested)
                        {
                            break;
                        }
                        catch (Exception ex)
                        {
                            logger?.LogWarning(ex, "Message analysis job failed. MessageId: {messageId}", messageId);
                        }
                        finally
                        {
                            rerun = queue.MarkCompleted(messageId);
                        }

                        if (stoppingToken.IsCancellationRequested)
                        {
                            break;
                        }
                    }
                    while (rerun);
                }
            }
            catch (OperationCanceledException) when (stoppingToken.IsCancellationRequested)
            {
            }
        }

        private async Task BackfillAsync(CancellationToken stoppingToken)
        {
            try
            {
                await Task.Yield();
                using var scope = scopeFactory.CreateScope();
                var dbContext = scope.ServiceProvider.GetRequiredService<Smtp4devDbContext>();
                var ids = await dbContext.Messages
                    .AsNoTracking()
                    .Where(m => m.AnalysisStatus == null || m.AnalysisStatus == AnalysisStatuses.Pending)
                    .Select(m => m.Id)
                    .ToListAsync(stoppingToken)
                    .ConfigureAwait(false);

                foreach (var id in ids)
                {
                    queue.Enqueue(id);
                }

                if (ids.Count > 0)
                {
                    logger?.LogInformation("Queued {count} message(s) for analysis backfill", ids.Count);
                }
            }
            catch (OperationCanceledException) when (stoppingToken.IsCancellationRequested)
            {
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Failed to queue messages for analysis backfill");
            }
        }
    }
}
