using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Rnwood.Smtp4dev.Migrations
{
    /// <inheritdoc />
    public partial class AddRspamdSpamScoring : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.AddColumn<bool>(
                name: "SpamIsSpam",
                table: "Messages",
                type: "INTEGER",
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "SpamRules",
                table: "Messages",
                type: "TEXT",
                nullable: true);

            migrationBuilder.AddColumn<double>(
                name: "SpamScore",
                table: "Messages",
                type: "REAL",
                nullable: true);

            migrationBuilder.AddColumn<double>(
                name: "SpamThreshold",
                table: "Messages",
                type: "REAL",
                nullable: true);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropColumn(
                name: "SpamIsSpam",
                table: "Messages");

            migrationBuilder.DropColumn(
                name: "SpamRules",
                table: "Messages");

            migrationBuilder.DropColumn(
                name: "SpamScore",
                table: "Messages");

            migrationBuilder.DropColumn(
                name: "SpamThreshold",
                table: "Messages");
        }
    }
}
