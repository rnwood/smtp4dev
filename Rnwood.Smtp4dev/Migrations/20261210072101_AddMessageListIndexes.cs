using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Rnwood.Smtp4dev.Migrations
{
    /// <inheritdoc />
    public partial class AddMessageListIndexes : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropIndex(
                name: "IX_Messages_MailboxFolderId",
                table: "Messages");

            migrationBuilder.DropIndex(
                name: "IX_Messages_MailboxId",
                table: "Messages");

            migrationBuilder.CreateIndex(
                name: "IX_Messages_MailboxFolderId_ReceivedDate",
                table: "Messages",
                columns: new[] { "MailboxFolderId", "ReceivedDate" });

            migrationBuilder.CreateIndex(
                name: "IX_Messages_MailboxId_ReceivedDate",
                table: "Messages",
                columns: new[] { "MailboxId", "ReceivedDate" });
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropIndex(
                name: "IX_Messages_MailboxFolderId_ReceivedDate",
                table: "Messages");

            migrationBuilder.DropIndex(
                name: "IX_Messages_MailboxId_ReceivedDate",
                table: "Messages");

            migrationBuilder.CreateIndex(
                name: "IX_Messages_MailboxFolderId",
                table: "Messages",
                column: "MailboxFolderId");

            migrationBuilder.CreateIndex(
                name: "IX_Messages_MailboxId",
                table: "Messages",
                column: "MailboxId");
        }
    }
}
