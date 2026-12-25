using Rnwood.Smtp4dev.Access;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;

namespace Rnwood.Smtp4dev.Controllers
{
    public class HomeController : Controller
    {
        [AllowMailboxUser(MailboxUserScope.General)]
        public IActionResult Index()
        {
            return View();
        }

        [AllowMailboxUser(MailboxUserScope.General)]
        public IActionResult Error()
        {
            ViewData["RequestId"] = Activity.Current?.Id ?? HttpContext.TraceIdentifier;
            return View();
        }
    }
}
