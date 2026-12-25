using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using Microsoft.AspNetCore.SignalR;
using Rnwood.Smtp4dev.Access;

namespace Rnwood.Smtp4dev.Hubs
{
    /// <summary>
    /// Sends notifications to the connected web interfaces. Each user gets only those about data they can access.
    /// </summary>
    public class NotificationsHub
    {
        private const string AllMailboxes = "*";

        private readonly IHubContext<ClientNotificationsHub> hubContext;
        private readonly ConnectedClients connectedClients;

        public NotificationsHub()
        {
        }

        public NotificationsHub(IHubContext<ClientNotificationsHub> hubContext, ConnectedClients connectedClients)
        {
            this.hubContext = hubContext;
            this.connectedClients = connectedClients;
        }

        public Task OnMessagesChanged(string mailbox)
        {
            return SendToMailbox(mailbox, "messageschanged", mailbox);
        }

        public virtual Task OnMessageAnalysisChanged(Guid messageId, string mailbox, object analysis)
        {
            return SendToMailbox(mailbox, "messageanalysischanged", new { messageId, mailbox, analysis });
        }

        public Task OnFoldersChanged(string mailbox)
        {
            return SendToMailbox(mailbox, "folderschanged", mailbox);
        }

        public Task onServerChanged()
        {
            return Send(_ => true, "serverchanged");
        }

        public Task OnSessionsChanged()
        {
            return Send(access => access.IsAdmin, "sessionschanged");
        }

        public Task OnSessionUpdated(Guid sessionId)
        {
            return Send(access => access.IsAdmin, "sessionupdated", sessionId);
        }

        public Task OnMailboxesChanged()
        {
            return Send(_ => true, "mailboxeschanged");
        }

        public Task OnServerLogReceived(Service.LogEntry logEntry)
        {
            return Send(access => access.IsAdmin, "serverlogreceived", logEntry);
        }

        private Task SendToMailbox(string mailbox, string method, object argument)
        {
            return Send(access => mailbox == AllMailboxes || access.CanAccessMailbox(mailbox), method, argument);
        }

        private Task Send(Func<UserAccess, bool> isAllowed, string method, params object[] arguments)
        {
            if (hubContext == null)
            {
                return Task.CompletedTask;
            }

            IReadOnlyList<string> connections = connectedClients.Where(isAllowed);
            return connections.Count == 0
                ? Task.CompletedTask
                : hubContext.Clients.Clients(connections).SendCoreAsync(method, arguments);
        }
    }
}
