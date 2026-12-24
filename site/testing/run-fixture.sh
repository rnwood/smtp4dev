#!/usr/bin/env bash
set -euo pipefail

slug="${1:?usage: run-fixture.sh <slug>}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fixtures="$root/site/testing/frameworks"
tmp="${RUNNER_TEMP:-/tmp}"

echo "::group::Running integration fixture: $slug"
case "$slug" in
  aspnet-core)
    dotnet test "$fixtures/aspnet-core/Tests/Tests.csproj" --nologo
    ;;
  express|nextjs|nestjs)
    cd "$fixtures/$slug"
    npm ci --no-audit --no-fund
    npm test
    ;;
  python|django|flask|fastapi)
    cd "$fixtures/$slug"
    python -m pip install -r requirements.txt
    python -m pytest -q
    ;;
  php)
    cd "$fixtures/php"
    composer install --no-interaction --no-progress
    vendor/bin/phpunit --colors=never
    ;;
  laravel)
    app="$tmp/laravel-fixture-app"
    rm -rf "$app"
    composer create-project laravel/laravel "$app" --no-interaction --prefer-dist --no-progress
    cp -R "$fixtures/laravel/app/." "$app/app/"
    cp -R "$fixtures/laravel/routes/." "$app/routes/"
    cp -R "$fixtures/laravel/tests/." "$app/tests/"
    cd "$app"
    php artisan test --filter='EmailCliTest|EmailApiTest'
    ;;
  symfony)
    app="$tmp/symfony-fixture-app"
    rm -rf "$app"
    composer create-project symfony/skeleton "$app" --no-interaction --prefer-dist --no-progress
    cd "$app"
    composer require symfony/mailer symfony/http-client --no-interaction --no-progress
    composer require --dev symfony/test-pack --no-interaction --no-progress
    cp "$fixtures/symfony/src/Controller/WelcomeController.php" src/Controller/WelcomeController.php
    cp "$fixtures/symfony/config/routes.yaml" config/routes.yaml
    mkdir -p tests/Support
    cp "$fixtures/symfony/tests/Support/Smtp4dev.php" tests/Support/Smtp4dev.php
    cp "$fixtures/symfony/tests/EmailCliTest.php" tests/EmailCliTest.php
    cp "$fixtures/symfony/tests/EmailApiTest.php" tests/EmailApiTest.php
    php vendor/bin/phpunit --colors=never --filter 'EmailCliTest|EmailApiTest'
    ;;
  rails)
    cd "$fixtures/rails"
    bundle config set --local path vendor/bundle
    bundle install --jobs 4 --retry 3
    bundle exec ruby -Itest test/integration/email_cli_test.rb
    bundle exec ruby -Itest test/integration/email_api_test.rb
    ;;
  spring-boot)
    cd "$fixtures/spring-boot"
    mvn -B -q test
    ;;
  go)
    cd "$fixtures/go"
    go test -v ./...
    ;;
  rust)
    cd "$fixtures/rust"
    cargo test
    ;;
  phoenix)
    cd "$fixtures/phoenix"
    mix local.hex --force
    mix local.rebar --force
    mix deps.get
    mix test
    ;;
  *)
    echo "Unknown fixture: $slug" >&2
    exit 1
    ;;
esac
echo "::endgroup::"
