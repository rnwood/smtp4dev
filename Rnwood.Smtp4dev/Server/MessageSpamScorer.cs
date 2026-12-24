using System.Threading.Tasks;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// Applies the bundled Rspamd WASI spam score to a message.
    /// </summary>
    public class MessageSpamScorer
    {
        private readonly IOptionsMonitor<ServerOptions> optionsMonitor;
        private readonly RspamdService rspamdService;

        public MessageSpamScorer(IOptionsMonitor<ServerOptions> optionsMonitor, RspamdService rspamdService)
        {
            this.optionsMonitor = optionsMonitor;
            this.rspamdService = rspamdService;
        }

        public async Task ScoreMessageAsync(DbModel.Message message)
        {
            await rspamdService.ScoreMessageAsync(message);
        }

        public void ScoreMessage(DbModel.Message message)
        {
            ScoreMessageAsync(message).GetAwaiter().GetResult();
        }
    }
}
