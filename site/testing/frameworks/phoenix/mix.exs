defmodule MailDemo.MixProject do
  use Mix.Project

  def project do
    [
      app: :mail_demo,
      version: "0.1.0",
      elixir: "~> 1.17",
      start_permanent: Mix.env() == :prod,
      deps: deps()
    ]
  end

  def application do
    [
      extra_applications: [:logger, :inets, :ssl]
    ]
  end

  defp deps do
    [
      {:swoosh, "~> 1.16"},
      {:gen_smtp, "~> 1.2"},
      {:hackney, "~> 1.20"},
      {:jason, "~> 1.4"}
    ]
  end
end
