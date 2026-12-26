import * as assert from 'assert';
import * as vscode from 'vscode';
import {
    DOCUMENT_PROJECT_METHOD,
    DocumentLike,
    holdsProject,
    isAlwaysRead,
    isProjectDocument,
    namesRinx,
    projectMarkdown,
    ProjectClient,
    StartWhenNeeded,
} from '../../projects';

/** The document at `path`, in the language `languageId`. */
function documentAt(path: string, languageId: string): DocumentLike {
    return { uri: vscode.Uri.file(path), languageId };
}

/** A client whose server says a project holds the documents below `/docs/`, noting what it is asked. */
function clientOfDocs(): { client: ProjectClient; asked: string[] } {
    const asked: string[] = [];
    const client: ProjectClient = {
        sendRequest: (method, params) => {
            asked.push(method);
            const held = params.textDocument.uri.startsWith('file:///docs/');
            return Promise.resolve(held ? { kind: 'sphinx', conf: 'docs/conf.py' } : null);
        },
    };
    return { client, asked };
}

/** A starter needed as `isNeeded` says, and how often it ran. */
function counted(isNeeded: () => boolean): { starter: StartWhenNeeded; runs: () => number } {
    let runs = 0;
    const starter = new StartWhenNeeded(
        () => {
            runs++;
        },
        () => Promise.resolve(isNeeded()),
    );
    return { starter, runs: () => runs };
}

suite('Projects Test Suite', () => {
    test('isAlwaysRead: reStructuredText alone', () => {
        assert.ok(isAlwaysRead(documentAt('/a.rst', 'restructuredtext')));
        assert.ok(!isAlwaysRead(documentAt('/a.md', 'markdown')));
    });

    test('isProjectDocument: Markdown is when the server names its project', async () => {
        // Given
        const { client, asked } = clientOfDocs();

        // When / Then
        assert.ok(await isProjectDocument(client, documentAt('/docs/a.md', 'markdown')));
        assert.ok(!(await isProjectDocument(client, documentAt('/README.md', 'markdown'))));
        assert.deepStrictEqual(asked, [DOCUMENT_PROJECT_METHOD, DOCUMENT_PROJECT_METHOD]);
    });

    test('isProjectDocument: the server is not asked about any other language', async () => {
        // Given
        const { client, asked } = clientOfDocs();

        // When / Then
        assert.ok(await isProjectDocument(client, documentAt('/a.rst', 'restructuredtext')));
        assert.ok(!(await isProjectDocument(client, documentAt('/docs/a.py', 'python'))));
        assert.deepStrictEqual(asked, []);
    });

    test('isProjectDocument: no Markdown is without an answer', async () => {
        // Given
        const failing: ProjectClient = { sendRequest: () => Promise.reject(new Error('stopped')) };
        const document = documentAt('/docs/a.md', 'markdown');

        // When / Then
        assert.ok(!(await isProjectDocument(undefined, document)));
        assert.ok(!(await isProjectDocument(failing, document)));
    });

    test('projectMarkdown: names each Markdown file of a project once', async () => {
        // Given
        const page = documentAt('/docs/a.md', 'markdown');
        const documents = [
            page,
            page,
            documentAt('/README.md', 'markdown'),
            documentAt('/docs/b.rst', 'restructuredtext'),
        ];

        // When
        const held = await projectMarkdown(clientOfDocs().client, documents);

        // Then
        assert.deepStrictEqual(held, ['file:///docs/a.md']);
    });

    test('namesRinx: outside comments, as a word', () => {
        assert.ok(namesRinx('module(name = "docs")\nbazel_dep(name = "rinx", version = "0.2.1")\n'));
        assert.ok(!namesRinx('# rinx would be nice\nbazel_dep(name = "rinxlike")\n'));
    });

    test('holdsProject: a conf.py, or a Bazel workspace depending on rinx', async () => {
        // Given
        const files = (conf: boolean, ...modules: string[]) => ({
            hasConf: () => Promise.resolve(conf),
            moduleFiles: () => Promise.resolve(modules),
        });

        // When / Then
        assert.ok(await holdsProject(files(true)));
        assert.ok(await holdsProject(files(false, '', 'bazel_dep(name = "rinx")')));
        assert.ok(!(await holdsProject(files(false, 'bazel_dep(name = "rules_cc")'))));
        assert.ok(!(await holdsProject(files(false))));
    });

    test('StartWhenNeeded: a check starts it only when it is needed, and once', async () => {
        // Given
        let isNeeded = false;
        const { starter, runs } = counted(() => isNeeded);
        await starter.check();
        assert.strictEqual(runs(), 0);

        // When
        isNeeded = true;
        await Promise.all([starter.check(), starter.check()]);

        // Then
        assert.strictEqual(runs(), 1);
    });

    test('StartWhenNeeded: it starts at once when told to, and once', async () => {
        // Given
        const { starter, runs } = counted(() => true);

        // When
        starter.start();
        starter.start();
        await starter.check();

        // Then
        assert.strictEqual(runs(), 1);
    });
});
