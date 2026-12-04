<?php

declare(strict_types=1);

namespace Conformance;

use Illuminate\Support\Facades\Blade;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Validator;
use Illuminate\View\ViewException;
use Orchestra\Testbench\TestCase;
use PHPUnit\Framework\Attributes\DataProvider;
use RyanChandler\LaravelCloudflareTurnstile\Client;
use RyanChandler\LaravelCloudflareTurnstile\Contracts\ClientInterface;
use RyanChandler\LaravelCloudflareTurnstile\Facades\Turnstile as Facade;
use RyanChandler\LaravelCloudflareTurnstile\LaravelCloudflareTurnstileServiceProvider;
use RyanChandler\LaravelCloudflareTurnstile\Responses\SiteverifyResponse;
use RyanChandler\LaravelCloudflareTurnstile\Rules\Turnstile;
use RyanChandler\LaravelCloudflareTurnstile\Testing\FakeClient;

/**
 * Generates the shared PHP parity fixtures in conformance/fixtures from
 * ryangjchandler/laravel-cloudflare-turnstile itself.
 *
 * Each case writes one fragment to fixtures/.fragments/<group>/<id>.json. assemble.php then joins the
 * fragments, in the order of conformance/cases, into the fixture files. Nothing here reaches the
 * network: every HTTP answer is scripted and every secret is one of Cloudflare's published test keys.
 */
final class GenerateTest extends TestCase
{
    private const ROOT = __DIR__.'/../..';

    /** Scratch space for per-case fragments; assemble.php removes it. */
    public const FRAGMENTS = self::ROOT.'/fixtures/.fragments';

    /** A synthetic key, so fixtures never depend on a real secret. */
    public const APP_KEY = 'base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=';

    public const TEST_SECRET = '1x0000000000000000000000000000000AA';

    public const SITEVERIFY_URL = 'https://challenges.cloudflare.com/turnstile/v0/siteverify';

    protected function getPackageProviders($app): array
    {
        return [LaravelCloudflareTurnstileServiceProvider::class];
    }

    protected function getPackageAliases($app): array
    {
        return ['LaravelCloudflareTurnstile' => Facade::class];
    }

    protected function defineEnvironment($app): void
    {
        $app['config']->set('app.key', self::APP_KEY);
        $app['config']->set('app.url', 'http://localhost');
        $app['config']->set('app.locale', 'en');
        $app['config']->set('app.fallback_locale', 'en');
        $app['config']->set('app.timezone', 'UTC');
        $app['config']->set('cache.default', 'array');
        $app['config']->set('session.driver', 'array');
    }

    // ---------------------------------------------------------------- cases

    /** @return array<string, array{string, array<string, mixed>}> */
    public static function cases(): array
    {
        $out = [];
        foreach (glob(self::ROOT.'/cases/*.json') as $file) {
            $group = json_decode((string) file_get_contents($file), true, 512, JSON_THROW_ON_ERROR);
            foreach ($group['cases'] as $case) {
                $out[$group['group'].':'.$case['id']] = [$group['group'], $case];
            }
        }

        return $out;
    }

    #[DataProvider('cases')]
    public function test_case(string $group, array $case): void
    {
        $method = 'run'.ucfirst($group);
        $result = $this->{$method}($case);

        $dir = self::FRAGMENTS.'/'.$group;
        if (! is_dir($dir)) {
            mkdir($dir, 0777, true);
        }
        // `kit parity sync` copies only fixtures/, so each record carries its own input.
        $json = json_encode(
            ['case' => $case] + $result,
            JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR
        );
        file_put_contents($dir.'/'.$case['id'].'.json', $json."\n");
        $this->assertSame($case['id'], json_decode($json, true, 512, JSON_THROW_ON_ERROR)['case']['id']);
    }

    // ---------------------------------------------------------------- client

    private function runClient(array $case): array
    {
        config(['services.turnstile.secret' => self::TEST_SECRET]);

        if (($case['op'] ?? null) === 'response') {
            $response = $case['factory'] === 'success'
                ? SiteverifyResponse::success()
                : SiteverifyResponse::failure($case['error_codes'] ?? []);

            return [
                'class' => $response::class,
                'success' => $response->success,
                'error_codes' => $response->errorCodes,
                'to_array' => $response->toArray(),
                'implements_arrayable' => $response instanceof \Illuminate\Contracts\Support\Arrayable,
            ];
        }

        if ($case['id'] === 'client_interface_binding') {
            $first = app(ClientInterface::class);
            $second = app(ClientInterface::class);

            return [
                'resolved_class' => $first::class,
                'is_client' => $first instanceof Client,
                'same_instance' => $first === $second,
                'scoped_binding' => in_array(ClientInterface::class, (new \ReflectionProperty($this->app, 'scopedInstances'))->getValue($this->app), true),
            ];
        }

        if ($case['id'] === 'client_interface_shape') {
            $interface = new \ReflectionClass(ClientInterface::class);
            $client = new \ReflectionClass(Client::class);
            $shape = fn (\ReflectionNamedType|null $type) => $type?->getName();

            return [
                'interface_methods' => array_map(
                    fn ($method) => [
                        'name' => $method->getName(),
                        'parameters' => array_map(
                            fn ($parameter) => ['name' => $parameter->getName(), 'type' => $shape($parameter->getType())],
                            $method->getParameters()
                        ),
                    ],
                    $interface->getMethods()
                ),
                'interface_constants' => $interface->getConstants(),
                'client_constructor' => array_map(
                    fn ($parameter) => ['name' => $parameter->getName(), 'type' => $shape($parameter->getType())],
                    $client->getConstructor()->getParameters()
                ),
            ];
        }

        if ($case['id'] === 'response_construct_public_fields') {
            $response = new SiteverifyResponse(false, ['bad-request', 'internal-error']);

            return [
                'class' => $response::class,
                'success' => $response->success,
                'error_codes' => $response->errorCodes,
                'to_array' => $response->toArray(),
                'properties' => array_map(
                    fn ($property) => ['name' => $property->getName(), 'public' => $property->isPublic(), 'readonly' => $property->isReadOnly()],
                    (new \ReflectionClass($response))->getProperties()
                ),
            ];
        }

        if ($case['id'] === 'client_dummy_constant') {
            return ['constant' => ClientInterface::RESPONSE_DUMMY_TOKEN];
        }

        return ['dummy' => (new Client(self::TEST_SECRET))->dummy()];
    }

    // ---------------------------------------------------------------- siteverify

    private function runSiteverify(array $case): array
    {
        config(['services.turnstile.secret' => $case['config_secret'] ?? null]);

        if (($case['op'] ?? null) === 'dummy') {
            return ['dummy' => (new Client($case['constructor_secret']))->dummy()];
        }

        $http = new ScriptedHttp($case['attempts']);
        $response = (new Client($case['constructor_secret']))->siteverify(self::text($case['token']));

        return $http->record() + [
            'config_secret' => $case['config_secret'] ?? null,
            'constructor_secret' => $case['constructor_secret'],
            'token_length' => strlen(self::text($case['token'])),
            'response_class' => $response::class,
            'success' => $response->success,
            'error_codes' => $response->errorCodes,
            'to_array' => $response->toArray(),
        ];
    }

    // ---------------------------------------------------------------- fake

    private function runFake(array $case): array
    {
        $fake = new FakeClient;

        if (($case['op'] ?? null) === 'dummy') {
            return ['class' => $fake::class, 'dummy' => $fake->dummy()];
        }

        $steps = [];
        foreach ($case['steps'] as $step) {
            $fake->{$step}();
            $steps[] = ['step' => $step];
        }
        $response = $fake->siteverify($case['token']);

        return [
            'class' => $fake::class,
            'steps' => $steps,
            'token' => $case['token'],
            'success' => $response->success,
            'error_codes' => $response->errorCodes,
        ];
    }

    // ---------------------------------------------------------------- facade

    private function runFacade(array $case): array
    {
        // Without a configured secret, resolving the client through the container throws a TypeError.
        config(['services.turnstile.secret' => array_key_exists('config_secret', $case) ? $case['config_secret'] : self::TEST_SECRET]);

        try {
            if (($case['op'] ?? null) === 'dummy') {
                return ['kind' => 'result', 'dummy' => Facade::dummy()];
            }

            if (($case['op'] ?? null) === 'fake') {
                $fake = Facade::fake();
                $steps = [];
                foreach ($case['steps'] ?? [] as $step) {
                    Facade::{$step}();
                    $steps[] = ['step' => $step];
                }
                $response = Facade::siteverify('XXXX.DUMMY.TOKEN.XXXX');

                return [
                    'kind' => 'result',
                    'class' => $fake::class,
                    'implements_fake' => $fake instanceof \Illuminate\Support\Testing\Fakes\Fake,
                    'dummy' => $fake->dummy(),
                    'steps' => $steps,
                    'success' => $response->success,
                    'error_codes' => $response->errorCodes,
                ];
            }

            $http = new ScriptedHttp($case['attempts']);
            $response = Facade::siteverify($case['token']);

            return ['kind' => 'result'] + $http->record() + [
                'response_class' => $response::class,
                'success' => $response->success,
                'error_codes' => $response->errorCodes,
            ];
        } catch (\Throwable $e) {
            return ['kind' => 'exception', 'class' => $e::class, 'message' => self::withoutPaths($e->getMessage())];
        }
    }

    // ---------------------------------------------------------------- validation

    private function runValidation(array $case): array
    {
        app()->setLocale($case['locale']);

        if ($override = ($case['translation_override'] ?? null)) {
            // What `php artisan vendor:publish` leaves in lang/vendor/<namespace>/<locale>/.
            $root = self::scratch($case['id'].'/lang');
            $dir = $root.'/vendor/cloudflare-turnstile/'.$case['locale'];
            if (! is_dir($dir)) {
                mkdir($dir, 0777, true);
            }
            file_put_contents($dir.'/errors.php', "<?php\n\nreturn ".var_export($override, true).";\n");
            app('translator')->addPath($root);
        }

        $stub = new ScriptedClient($case['mock_response']);
        Facade::swap($stub);

        $rules = ['cf-turnstile-response' => array_map(
            fn ($rule) => $rule === 'turnstile' ? new Turnstile : $rule,
            $case['rules'] ?? ['turnstile']
        )];

        try {
            $validator = Validator::make(self::input($case['input']), $rules);
            $result = [
                'kind' => 'result',
                'passes' => $validator->passes(),
                'messages' => $validator->errors()->get('cf-turnstile-response'),
            ];
        } catch (\Throwable $e) {
            $result = ['kind' => 'exception', 'class' => $e::class, 'message' => self::withoutPaths($e->getMessage())];
        }

        return $result + [
            'locale' => $case['locale'],
            'rules' => $case['rules'] ?? ['turnstile'],
            'called' => $stub->calls,
        ];
    }

    // ---------------------------------------------------------------- views

    private function runViews(array $case): array
    {
        config(['services.turnstile.key' => $case['site_key'] ?? null]);

        if ($case['view_override'] ?? false) {
            // What `php artisan vendor:publish` leaves in resources/views/vendor/<namespace>/.
            $name = $case['component'] === 'scripts' ? 'scripts' : 'turnstile';
            $root = self::scratch($case['id'].'/views');
            $dir = $root.'/components';
            if (! is_dir($dir)) {
                mkdir($dir, 0777, true);
            }
            file_put_contents($dir.'/'.$name.'.blade.php', '<p data-override="{{ $attributes->get("data-x") }}"></p>'."\n");
            view()->getFinder()->prependNamespace('cloudflare-turnstile', $root);
        }

        $template = self::template($case);

        try {
            $html = Blade::render($template, ['__props' => $case['props']], true);
            $result = [
                'kind' => 'html',
                'html' => $html,
                'elements' => self::normalizeHtml($html),
            ];
        } catch (ViewException $e) {
            $result = ['kind' => 'exception', 'class' => $e::class, 'message' => self::withoutPaths($e->getMessage())];
        }

        return $result + [
            'template' => $template,
            'component' => $case['component'],
            'props' => (object) $case['props'],
            'site_key' => $case['site_key'] ?? null,
            'view_override' => (bool) ($case['view_override'] ?? false),
        ];
    }

    // ---------------------------------------------------------------- translations

    private function runTranslations(array $case): array
    {
        app()->setLocale($case['locale']);

        return ['locale' => $case['locale'], 'key' => $case['key'], 'message' => __('cloudflare-turnstile::errors.'.$case['key'])];
    }

    // ---------------------------------------------------------------- helpers

    /** A per-case scratch directory under the fragments, removed by assemble.php. */
    private static function scratch(string $name): string
    {
        $dir = self::FRAGMENTS.'/_scratch/'.$name;
        if (! is_dir($dir)) {
            mkdir($dir, 0777, true);
        }

        return $dir;
    }

    private static function text(string|array $value): string
    {
        if (is_array($value)) {
            return str_repeat($value['repeat'], $value['count']);
        }

        return $value;
    }

    /** @return array<string, mixed> */
    private static function input(array $input): array
    {
        if (! $input['present']) {
            return [];
        }

        $value = match ($input['type']) {
            'repeated_string' => str_repeat($input['char'], $input['length']),
            'null' => null,
            'array' => $input['value'],
            'int' => (int) $input['value'],
            'bool' => (bool) $input['value'],
            default => (string) $input['value'],
        };

        return ['cf-turnstile-response' => $value];
    }

    /** The Blade tag for a view case: every prop is bound dynamically, so values arrive unchanged. */
    private static function template(array $case): string
    {
        $tag = $case['component'] === 'scripts' ? '<x-turnstile.scripts' : '<x-turnstile';
        foreach ($case['props'] as $name => $value) {
            $tag .= ' :'.$name.'="$__props['.var_export($name, true).']"';
        }

        return $tag.' />';
    }

    /**
     * A small HTML tokenizer shared with the ports: every start tag with its attributes in order,
     * attribute values decoded, and the raw text of an element up to its closing tag.
     *
     * @return list<array<string, mixed>>
     */
    public static function normalizeHtml(string $html): array
    {
        $elements = [];
        $count = preg_match_all(
            '/<([a-zA-Z][a-zA-Z0-9:-]*)((?:\s+[^\s"\'=<>\/]+(?:\s*=\s*"[^"]*")?)*)\s*(\/?)>/',
            $html,
            $tags,
            PREG_OFFSET_CAPTURE
        );
        if (! $count) {
            return $elements;
        }

        foreach ($tags[0] as $i => [$markup, $offset]) {
            $name = $tags[1][$i][0];
            $attributes = [];
            preg_match_all('/([^\s"\'=<>\/]+)(?:\s*=\s*"([^"]*)")?/', $tags[2][$i][0], $matches, PREG_SET_ORDER);
            foreach ($matches as $match) {
                $attributes[] = [
                    $match[1],
                    array_key_exists(2, $match) ? html_entity_decode($match[2], ENT_QUOTES | ENT_HTML5, 'UTF-8') : null,
                ];
            }
            $element = ['tag' => strtolower($name), 'attributes' => $attributes];
            if ($tags[3][$i][0] !== '/') {
                $start = $offset + strlen($markup);
                $end = strpos($html, '</'.$name.'>', $start);
                $text = $end === false ? substr($html, $start) : substr($html, $start, $end - $start);
                if ($text !== '') {
                    $element['text'] = $text;
                }
            }
            $elements[] = $element;
        }

        return $elements;
    }

    /** Paths and line numbers differ between machines; keep the message only. */
    private static function withoutPaths(string $message): string
    {
        $message = (string) preg_replace('/ \(View: [^)]*\)/', '', $message);

        return (string) preg_replace('/, called in .*/s', '', $message);
    }
}

/** Answers the package's HTTP calls from an ordered script and records every request. */
final class ScriptedHttp
{
    /** @var list<array<string, mixed>> */
    public array $requests = [];

    /** @param list<array<string, mixed>> $attempts */
    public function __construct(private array $attempts)
    {
        Http::fake(function ($request) {
            $this->requests[] = [
                'method' => $request->method(),
                'url' => $request->url(),
                'headers' => self::headers($request->headers()),
                'form' => $request->data(),
                'body' => $request->body(),
            ];

            // Once the script is used up, its last answer repeats, so the attempt count is measured.
            $attempt = $this->attempts[min(count($this->requests), count($this->attempts)) - 1] ?? null;
            if ($attempt === null) {
                return Http::response('', 599);
            }
            if ($attempt['connection_error'] ?? false) {
                return Http::failedConnection();
            }

            return Http::response(self::body($attempt), $attempt['status'], $attempt['headers'] ?? []);
        });
    }

    /** @return array<string, mixed> */
    public function record(): array
    {
        return ['attempt_count' => count($this->requests), 'requests' => $this->requests];
    }

    /** @param array<string, list<string>> $headers */
    private static function headers(array $headers): array
    {
        $out = [];
        foreach ($headers as $name => $values) {
            $out[strtolower((string) $name)] = array_map('strval', array_values($values));
        }
        ksort($out);

        return $out;
    }

    private static function body(array $attempt): string
    {
        if (! isset($attempt['body_built'])) {
            return (string) ($attempt['body'] ?? '');
        }
        $built = $attempt['body_built'];

        return ($built['prefix'] ?? '')
            .(isset($built['fill']) ? str_repeat($built['fill']['char'], $built['fill']['count']) : '')
            .($built['suffix'] ?? '')
            .(isset($built['trailing_hex']) ? (string) hex2bin($built['trailing_hex']) : '');
    }
}

/** A ClientInterface stand-in that answers each case's scripted verdict and records what it was asked. */
final class ScriptedClient implements ClientInterface
{
    /** @var list<array{type: string, value: mixed}> */
    public array $calls = [];

    /** @param array{success: bool, error_codes: list<mixed>} $verdict */
    public function __construct(private array $verdict) {}

    public function siteverify(string $response): SiteverifyResponse
    {
        $this->calls[] = ['type' => gettype($response), 'value' => $response];

        return $this->verdict['success']
            ? SiteverifyResponse::success()
            : SiteverifyResponse::failure($this->verdict['error_codes']);
    }

    public function dummy(): string
    {
        return self::RESPONSE_DUMMY_TOKEN;
    }
}
