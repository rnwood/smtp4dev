using System;
using System.Linq;
using System.Security.Claims;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Access
{
    /// <summary>
    /// What a web/API user may see and change. Always resolved from the current settings, so changes apply immediately.
    /// </summary>
    public sealed record UserAccess
    {
        private static readonly UserAccess Full = new() { IsAdmin = true };
        private static readonly UserAccess None = new();

        private UserAccess()
        {
        }

        /// <summary>
        /// True if the user can access every mailbox, the sessions, the server log and the settings.
        /// </summary>
        public bool IsAdmin { get; private init; }

        /// <summary>
        /// The only mailbox available to a user who is not an admin.
        /// </summary>
        public string MailboxName { get; private init; }

        public bool CanAccessMailbox(string mailboxName)
        {
            return IsAdmin || (MailboxName != null && string.Equals(MailboxName, mailboxName, StringComparison.Ordinal));
        }

        public static UserAccess Resolve(ServerOptions options, ClaimsPrincipal principal)
        {
            if (!options.WebAuthenticationRequired)
            {
                return Full;
            }

            string username = principal?.Identity?.IsAuthenticated == true ? principal.Identity.Name : null;
            UserOptions user = username == null
                ? null
                : options.Users?.FirstOrDefault(u => username.Equals(u.Username, StringComparison.CurrentCultureIgnoreCase));

            if (user == null)
            {
                return None;
            }

            return IsAdminUser(options.Users, user) ? Full : new UserAccess { MailboxName = GetMailboxName(user) };
        }

        /// <summary>
        /// Users marked as admin are the admins. When nobody is marked, the users of the default mailbox are.
        /// </summary>
        public static bool IsAdminUser(UserOptions[] users, UserOptions user)
        {
            return users.Any(u => u.IsAdmin)
                ? user.IsAdmin
                : GetMailboxName(user) == MailboxOptions.DEFAULTNAME;
        }

        public static bool HasAdmin(UserOptions[] users)
        {
            return users?.Any(u => IsAdminUser(users, u)) ?? false;
        }

        private static string GetMailboxName(UserOptions user)
        {
            return string.IsNullOrEmpty(user.DefaultMailbox) ? MailboxOptions.DEFAULTNAME : user.DefaultMailbox;
        }
    }
}
