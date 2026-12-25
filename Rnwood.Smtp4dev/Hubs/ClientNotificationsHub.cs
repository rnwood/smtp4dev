using System;
using System.Threading.Tasks;
using Microsoft.AspNetCore.SignalR;

namespace Rnwood.Smtp4dev.Hubs
{
    /// <summary>
    /// Endpoint the web interface connects to. <see cref="NotificationsHub"/> sends the notifications.
    /// </summary>
    public class ClientNotificationsHub : Hub
    {
        private readonly ConnectedClients connectedClients;

        public ClientNotificationsHub(ConnectedClients connectedClients)
        {
            this.connectedClients = connectedClients;
        }

        public override Task OnConnectedAsync()
        {
            connectedClients.Add(Context.ConnectionId, Context.User);
            return base.OnConnectedAsync();
        }

        public override Task OnDisconnectedAsync(Exception exception)
        {
            connectedClients.Remove(Context.ConnectionId);
            return base.OnDisconnectedAsync(exception);
        }
    }
}
