import * as assert from 'assert';
import * as fs from 'fs';
import * as path from 'path';
import { DOCUMENT_LANGUAGES, isDocumentLanguage } from '../../languages';
import { PROJECT_MARKDOWN_KEY } from '../../projects';

/** The extension's root, from out/test/unit where this test runs. */
const root = path.resolve(__dirname, '../../..');

/** The value at `keys` in the JSON file `file`, if there is one. */
function readJson(file: string, ...keys: string[]): unknown {
    let value: unknown = JSON.parse(fs.readFileSync(path.join(root, file), 'utf8'));
    for (const key of keys) {
        value = typeof value === 'object' && value !== null ? Reflect.get(value, key) : undefined;
    }
    return value;
}

/** The string at `keys` in the JSON file `file`, if there is one. */
function readString(file: string, ...keys: string[]): string | undefined {
    const value = readJson(file, ...keys);
    return typeof value === 'string' ? value : undefined;
}

/** The objects of the array at `keys` in the JSON file `file`, if there is one. */
function readObjects(file: string, ...keys: string[]): Record<string, unknown>[] {
    const value = readJson(file, ...keys);
    return Array.isArray(value)
        ? value.filter((item): item is Record<string, unknown> => typeof item === 'object' && item !== null)
        : [];
}

/** The `[major, minor]` a version or a `^`/`>=` range starts at. */
function majorMinor(version: string): [number, number] {
    const match = /(\d+)\.(\d+)/.exec(version);
    assert.ok(match, `not a version: ${version}`);
    return [Number(match[1]), Number(match[2])];
}

suite('Manifest Test Suite', () => {
    test('majorMinor: reads a range and a plain version', () => {
        assert.deepStrictEqual(majorMinor('^1.138.0'), [1, 138]);
        assert.deepStrictEqual(majorMinor('1.140.2'), [1, 140]);
    });

    // vsce refuses to package an extension whose @types/vscode describes a
    // newer API than engines.vscode promises to run on; failing here says so
    // on the pull request that raised one without the other.
    test('@types/vscode describes no API newer than engines.vscode allows', () => {
        const engine = readString('package.json', 'engines', 'vscode');
        const types = readString('node_modules/@types/vscode/package.json', 'version');
        assert.ok(engine && types);
        const [engineMajor, engineMinor] = majorMinor(engine);
        const [typesMajor, typesMinor] = majorMinor(types);
        assert.ok(
            typesMajor < engineMajor || (typesMajor === engineMajor && typesMinor <= engineMinor),
            `@types/vscode ${types} is newer than engines.vscode ${engine}; raise engines.vscode to match`,
        );
    });

    // The icon in a reStructuredText editor's title bar, as Markdown has one:
    // VS Code shows a `navigation` entry with an icon in the toolbar rather
    // than in the overflow menu, and the API cannot observe either.
    test('rinx.showPreview is an icon in the title bar of a reStructuredText editor', () => {
        // Given the manifest's commands and title-bar menu
        const command = readObjects('package.json', 'contributes', 'commands').find(
            (entry) => entry.command === 'rinx.showPreview',
        );
        const menu = readObjects('package.json', 'contributes', 'menus', 'editor/title').find(
            (entry) => entry.command === 'rinx.showPreview',
        );

        // When / Then the command has an icon, shown in the toolbar for the documents rinx reads only
        assert.strictEqual(command?.icon, '$(open-preview)');
        assert.strictEqual(menu?.group, 'navigation');
        const languages = [...String(menu?.when).matchAll(/\beditorLangId == (\w+)/g)].map((match) => match[1]);
        assert.deepStrictEqual(languages, DOCUMENT_LANGUAGES);
    });

    // VS Code has a Markdown preview of its own, whose icon and keys a README
    // keeps for itself.
    test('the manifest leaves Markdown outside a project to VS Code', () => {
        // Given
        const menu = readObjects('package.json', 'contributes', 'menus', 'editor/title')[0];

        // When
        const markdown = String(menu.when)
            .split('||')
            .find((clause) => clause.includes('editorLangId == markdown'));

        // Then the icon asks for the file among the projects' own, and no key is bound
        assert.ok(markdown?.includes(`resource in ${PROJECT_MARKDOWN_KEY}`), String(menu.when));
        assert.strictEqual(readJson('package.json', 'contributes', 'keybindings'), undefined);
    });

    test('the manifest names the languages that languages.ts lists', () => {
        // Given what the manifest does for each language it names
        const events = readJson('package.json', 'activationEvents');
        const scopes = readObjects('package.json', 'contributes', 'semanticTokenScopes');
        const defaults = readJson('package.json', 'contributes', 'configurationDefaults');

        // When / Then each is named once in each place
        assert.deepStrictEqual(
            events,
            DOCUMENT_LANGUAGES.map((language) => `onLanguage:${language}`),
        );
        assert.deepStrictEqual(
            scopes.map((entry) => entry.language),
            DOCUMENT_LANGUAGES,
        );
        assert.deepStrictEqual(
            Object.keys(typeof defaults === 'object' && defaults !== null ? defaults : {}),
            DOCUMENT_LANGUAGES.map((language) => `[${language}]`),
        );
    });

    test('isDocumentLanguage: takes the listed languages alone', () => {
        assert.ok(DOCUMENT_LANGUAGES.every(isDocumentLanguage));
        assert.ok(!isDocumentLanguage('plaintext'));
    });
});
