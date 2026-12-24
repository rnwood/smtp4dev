using Microsoft.AspNetCore.Connections.Features;
using Microsoft.AspNetCore.SignalR;
using Rnwood.Smtp4dev.DbModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;

namespace Rnwood.Smtp4dev.Hubs
{
    public class NotificationsHub : Hub
    {
        public override Task OnConnectedAsync()
        {
            var heartbeat = Context.Features.Get<IConnectionHeartbeatFeature>();
            
           

            heartbeat.OnHeartbeat(a =>
            {

            }, null);

            return base.OnConnectedAsync();
        }

        

        public async Task OnMessagesChanged(string mailbox)
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("messageschanged", mailbox);
            }
        }

        public virtual async Task OnMessageAnalysisChanged(Guid messageId, string mailbox, object analysis)
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("messageanalysischanged", new { messageId, mailbox, analysis });
            }
        }

        public async Task OnFoldersChanged(string mailbox)
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("folderschanged", mailbox);
            }
        }

        public async Task onServerChanged()
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("serverchanged");
            }
        }

        public async Task OnSessionsChanged()
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("sessionschanged");
            }
        }

        public async Task OnSessionUpdated(Guid sessionId)
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("sessionupdated", sessionId);
            }
        }

        public async Task OnMailboxesChanged()
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("mailboxeschanged");
            }
        }

        public async Task OnServerLogReceived(Service.LogEntry logEntry)
        {
            if (Clients != null)
            {
                await Clients.All.SendAsync("serverlogreceived", logEntry);
            }
        }
    }
}
