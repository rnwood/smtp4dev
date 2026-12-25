using System;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Http;
using Microsoft.AspNetCore.Mvc;
using Microsoft.AspNetCore.Mvc.Controllers;
using Microsoft.AspNetCore.Mvc.Filters;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Access
{
    /// <summary>
    /// Runs before every API action. A user who is not an admin gets only the actions marked with
    /// <see cref="AllowMailboxUserAttribute"/>, and only for their own mailbox.
    /// </summary>
    public class UserAccessFilter : IAsyncActionFilter
    {
        private const string MailboxParameter = "mailboxName";
        private const string MessageParameter = "id";

        private readonly IOptionsMonitor<ServerOptions> serverOptions;

        public UserAccessFilter(IOptionsMonitor<ServerOptions> serverOptions)
        {
            this.serverOptions = serverOptions;
        }

        public async Task OnActionExecutionAsync(ActionExecutingContext context, ActionExecutionDelegate next)
        {
            UserAccess access = UserAccess.Resolve(serverOptions.CurrentValue, context.HttpContext.User);

            if (!access.IsAdmin)
            {
                IActionResult refusal = await GetRefusal(context, access);

                if (refusal != null)
                {
                    context.Result = refusal;
                    return;
                }
            }

            await next();
        }

        private static async Task<IActionResult> GetRefusal(ActionExecutingContext context, UserAccess access)
        {
            var forbidden = new StatusCodeResult(StatusCodes.Status403Forbidden);
            var allowed = (context.ActionDescriptor as ControllerActionDescriptor)?.MethodInfo.GetCustomAttribute<AllowMailboxUserAttribute>();

            if (allowed == null || access.MailboxName == null)
            {
                return forbidden;
            }

            switch (allowed.Scope)
            {
                case MailboxUserScope.General:
                    return null;

                case MailboxUserScope.Mailbox:
                    // Without a mailbox in the request the action would fall back to the shared default mailbox.
                    if (!context.ActionArguments.TryGetValue(MailboxParameter, out object mailboxName) || !IsInRequest(context))
                    {
                        context.ActionArguments[MailboxParameter] = access.MailboxName;
                        return null;
                    }

                    return access.CanAccessMailbox(mailboxName as string) ? null : forbidden;

                case MailboxUserScope.Message:
                    if (!context.ActionArguments.TryGetValue(MessageParameter, out object value) || value is not Guid id)
                    {
                        return forbidden;
                    }

                    var repository = context.HttpContext.RequestServices.GetRequiredService<IMessagesRepository>();
                    string messageMailbox = await repository.GetAllMessages()
                        .Where(m => m.Id == id)
                        .Select(m => m.Mailbox.Name)
                        .FirstOrDefaultAsync();

                    // The same answer as for a message that does not exist.
                    return messageMailbox != null && access.CanAccessMailbox(messageMailbox) ? null : new NotFoundResult();

                default:
                    return forbidden;
            }
        }

        private static bool IsInRequest(ActionExecutingContext context)
        {
            return !string.IsNullOrEmpty(context.HttpContext.Request.Query[MailboxParameter]);
        }
    }
}
