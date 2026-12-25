using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Security.Claims;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.Access;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Hubs
{
    /// <summary>
    /// Open notification connections and their users.
    /// </summary>
    public class ConnectedClients
    {
        private readonly ConcurrentDictionary<string, ClaimsPrincipal> users = new();
        private readonly IOptionsMonitor<ServerOptions> serverOptions;

        public ConnectedClients(IOptionsMonitor<ServerOptions> serverOptions)
        {
            this.serverOptions = serverOptions;
        }

        public void Add(string connectionId, ClaimsPrincipal user)
        {
            users[connectionId] = user ?? new ClaimsPrincipal();
        }

        public void Remove(string connectionId)
        {
            users.TryRemove(connectionId, out _);
        }

        /// <summary>
        /// Connections whose user passes the check now, not at the time they connected.
        /// </summary>
        public IReadOnlyList<string> Where(Func<UserAccess, bool> isAllowed)
        {
            ServerOptions options = serverOptions.CurrentValue;
            return users.Where(c => isAllowed(UserAccess.Resolve(options, c.Value))).Select(c => c.Key).ToList();
        }
    }
}
