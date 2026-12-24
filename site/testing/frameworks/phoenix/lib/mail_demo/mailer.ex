defmodule MailDemo.Mailer do
  @moduledoc """
  Sends the welcome email through Swoosh's SMTP adapter.

  The port is passed in explicitly so CLI and API test suites can each target
  their own smtp4dev instance in parallel.
  """

  alias Swoosh.Email

  @spec deliver_welcome(String.t(), String.t(), non_neg_integer()) :: {:ok, term()} | {:error, term()}
  def deliver_welcome(to, name, smtp_port) do
    email =
      Email.new()
      |> Email.from({"MailDemo", "dev@example.com"})
      |> Email.to({name, to})
      |> Email.subject("Welcome aboard")
      |> Email.text_body("Hello #{name}, your account is ready.")

    config = [
      relay: "127.0.0.1",
      port: smtp_port,
      ssl: false,
      tls: :never,
      auth: :never,
      retries: 1
    ]

    Swoosh.Adapters.SMTP.deliver(email, config)
  end
end
