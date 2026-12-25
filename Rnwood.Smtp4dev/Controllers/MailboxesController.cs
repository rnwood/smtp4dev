using Rnwood.Smtp4dev.Access;
using System.Collections.Generic;
using System.Linq;
using Microsoft.AspNetCore.Mvc;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Controllers
{
    /// <summary>
    /// Returns information about the version of smtp4dev
    /// </summary>
    [Route("api/[controller]")]
    [ApiController]
    [UseEtagFilter]
    public class MailboxesController : Controller
    {
        private Smtp4devDbContext dbContext;
        private readonly IOptionsMonitor<ServerOptions> serverOptions;

        public MailboxesController(Smtp4devDbContext dbContext, IOptionsMonitor<ServerOptions> serverOptions)
        {
            this.dbContext = dbContext;
            this.serverOptions = serverOptions;
        }

        /// <summary>
        /// Gets list of mailboxes the current user can access.
        /// </summary>
        /// <returns></returns>
        [HttpGet]
        [AllowMailboxUser(MailboxUserScope.General)]
        public ActionResult<IList<Mailbox>> GetAll()
        {
            UserAccess access = UserAccess.Resolve(serverOptions.CurrentValue, this.User);
            return this.dbContext.Mailboxes.AsEnumerable().Where(m => access.CanAccessMailbox(m.Name)).ToList();
        }
    }
}