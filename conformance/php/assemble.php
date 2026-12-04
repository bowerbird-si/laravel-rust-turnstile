<?php

declare(strict_types=1);

/**
 * Joins the per-case fragments that GenerateTest wrote into the fixture files, in the order of
 * conformance/cases, and writes the manifest. Run by conformance/generate.sh after PHPUnit.
 */

$root = dirname(__DIR__);
$fixtures = $root.'/fixtures';
$fragments = $fixtures.'/.fragments';

if (! is_dir($fragments)) {
    fwrite(STDERR, "no fragments: run vendor/bin/phpunit first\n");
    exit(1);
}

$lock = json_decode((string) file_get_contents(__DIR__.'/composer.lock'), true, 512, JSON_THROW_ON_ERROR);
$versions = [];
foreach (array_merge($lock['packages'], $lock['packages-dev'] ?? []) as $package) {
    $versions[$package['name']] = $package['version'];
}

$encode = fn (mixed $value): string => json_encode(
    $value,
    JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR
)."\n";

$files = [];
$count = 0;

$caseFiles = glob($root.'/cases/*.json') ?: [];
sort($caseFiles);

foreach ($caseFiles as $file) {
    $group = json_decode((string) file_get_contents($file), true, 512, JSON_THROW_ON_ERROR);
    $desc = $group['description'] ?? ($group['group'].' parity cases');
    $cases = [];
    foreach ($group['cases'] as $case) {
        $path = $fragments.'/'.$group['group'].'/'.$case['id'].'.json';
        if (! is_file($path)) {
            fwrite(STDERR, "missing fragment for {$group['group']}:{$case['id']}\n");
            exit(1);
        }
        $cases[] = ['id' => $case['id'], 'ability' => $case['ability'], 'description' => $case['description']]
            + json_decode((string) file_get_contents($path), true, 512, JSON_THROW_ON_ERROR);
    }
    $count += count($cases);
    $files[$group['group'].'.json'] = count($cases).' cases: '.$desc;
    file_put_contents($fixtures.'/'.$group['group'].'.json', $encode([
        'group' => $group['group'],
        'description' => $desc,
        'cases' => $cases,
    ]));
}

$manifest = [
    'format_version' => 1,
    'generator' => 'conformance/php/tests/GenerateTest.php',
    'php' => PHP_VERSION,
    'packages' => [
        'ryangjchandler/laravel-cloudflare-turnstile' => $versions['ryangjchandler/laravel-cloudflare-turnstile'],
        'laravel/framework' => $versions['laravel/framework'],
        'spatie/laravel-package-tools' => $versions['spatie/laravel-package-tools'],
        'guzzlehttp/guzzle' => $versions['guzzlehttp/guzzle'],
        'orchestra/testbench' => $versions['orchestra/testbench'],
        'phpunit/phpunit' => $versions['phpunit/phpunit'],
    ],
    'app_key' => 'base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=',
    'locale' => 'en',
    'timezone' => 'UTC',
    'network' => 'none: every HTTP answer is scripted and every secret is a published Cloudflare test key',
    'case_count' => $count,
    'files' => $files + [
        'manifest.json' => 'This file.',
        'differences.json' => 'Hand-maintained: where the ports deliberately differ (not generated).',
    ],
];

file_put_contents($fixtures.'/manifest.json', $encode($manifest));

// The scratch space is not an output: remove it so the diff contract sees only the fixtures.
$remove = function (string $dir) use (&$remove): void {
    foreach (scandir($dir) ?: [] as $entry) {
        if ($entry === '.' || $entry === '..') {
            continue;
        }
        $path = $dir.'/'.$entry;
        is_dir($path) && ! is_link($path) ? $remove($path) : unlink($path);
    }
    rmdir($dir);
};
$remove($fragments);

fwrite(STDOUT, "wrote {$count} cases\n");
