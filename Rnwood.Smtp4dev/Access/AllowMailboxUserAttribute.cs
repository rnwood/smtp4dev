using System;

namespace Rnwood.Smtp4dev.Access
{
    public enum MailboxUserScope
    {
        /// <summary>The action itself returns only what the user may see.</summary>
        General,

        /// <summary>The action works on the mailbox in its 'mailboxName' parameter.</summary>
        Mailbox,

        /// <summary>The action works on the message in its 'id' parameter.</summary>
        Message
    }

    /// <summary>
    /// Opens an API action to users who are not admins. Every action without this attribute is for admins only.
    /// </summary>
    [AttributeUsage(AttributeTargets.Method)]
    public sealed class AllowMailboxUserAttribute : Attribute
    {
        public AllowMailboxUserAttribute(MailboxUserScope scope)
        {
            Scope = scope;
        }

        public MailboxUserScope Scope { get; }
    }
}
