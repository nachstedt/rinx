import * as assert from 'assert';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import * as vscode from 'vscode';
import { SCROLL_SYNC, THROTTLED } from '../../scrollSync';
import {
    escapeHtml,
    IMAGE_FILES,
    isExternalHref,
    LatestRequest,
    MAX_REPLACEMENTS,
    messagePage,
    NO_SERVER_PAGE,
    PRESENTATION_FILES,
    PREVIEW_LINK_METHOD,
    PREVIEW_METHOD,
    PreviewClient,
    PreviewLinkClient,
    PreviewLinkParams,
    PreviewLinkResult,
    PreviewParams,
    PageDelivery,
    PanelClient,
    PreviewPanel,
    renderPage,
    resolveLink,
    Shown,
    withPageUpdater,
} from '../../preview';
import { waitFor } from '../e2e/wait';

suite('Preview Test Suite', () => {
    test('IMAGE_FILES: watches every type of image the renderer knows', () => {
        // Given — the extensions of rinx_renderer's IMAGE_MEDIA_TYPES
        const extensions = ['svg', 'png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'ico', 'bmp'];

        // When
        const watched = /^\*\*\/\*\.\{(.*)\}$/.exec(IMAGE_FILES)?.[1].split(',');

        // Then
        assert.deepStrictEqual(watched, extensions);
    });

    test('PRESENTATION_FILES: watches what a rinx_site takes as its css and templates', () => {
        // Given — the extensions rules/site.bzl allows
        const extensions = ['css', 'html'];

        // When
        const watched = /^\*\*\/\*\.\{(.*)\}$/.exec(PRESENTATION_FILES)?.[1].split(',');

        // Then
        assert.deepStrictEqual(watched, extensions);
    });

    test('escapeHtml: escapes what HTML gives a meaning', () => {
        assert.strictEqual(escapeHtml('<a href="x">&</a>'), '&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;');
    });

    test('messagePage: shows the heading and the detail, escaped', () => {
        // When
        const page = messagePage('No page', 'cannot read `<page.html>`');

        // Then
        assert.ok(page.includes('<h1>No page</h1>'), page);
        assert.ok(page.includes('<p>cannot read `&lt;page.html&gt;`</p>'), page);
    });

    test('LatestRequest: only the request sent last is the latest', () => {
        // Given
        const requests = new LatestRequest();
        const first = requests.next();

        // When
        const second = requests.next();

        // Then
        assert.ok(!requests.isLatest(first));
        assert.ok(requests.isLatest(second));
    });

    test("renderPage: asks the server for the document's page, naming each block's line, and shows it", async () => {
        // Given
        const asked: [string, PreviewParams][] = [];
        const client: PreviewClient = {
            sendRequest: async (method, params) => {
                asked.push([method, params]);
                return { html: '<p>page</p>' };
            },
        };
        const document = vscode.Uri.file('/docs/index.rst');

        // When
        const page = await renderPage(client, document);

        // Then
        assert.deepStrictEqual(page, { kind: 'page', html: '<p>page</p>', document: document.toString() });
        assert.deepStrictEqual(asked, [
            [PREVIEW_METHOD, { textDocument: { uri: document.toString() }, sourceLines: true }],
        ]);
    });

    test('renderPage: asks for the page under the resource root', async () => {
        // Given
        const asked: PreviewParams[] = [];
        const client: PreviewClient = {
            sendRequest: async (_method, params) => {
                asked.push(params);
                return { html: '<p>page</p>' };
            },
        };
        const document = vscode.Uri.file('/docs/index.rst');

        // When
        await renderPage(client, document, 'https://webview/');

        // Then
        assert.deepStrictEqual(asked, [
            { textDocument: { uri: document.toString() }, sourceLines: true, resourceRoot: 'https://webview/' },
        ]);
    });

    test('renderPage: says why the server rendered no page', async () => {
        // Given
        const client: PreviewClient = {
            sendRequest: async () => {
                throw new Error('cannot read `page.html`');
            },
        };

        // When
        const page = await renderPage(client, vscode.Uri.file('/docs/index.rst'));

        // Then
        assert.strictEqual(page.kind, 'message');
        assert.ok(page.html.includes('The page could not be rendered'), page.html);
        assert.ok(page.html.includes('cannot read `page.html`'), page.html);
    });

    test('renderPage: says no server runs when there is none', async () => {
        // When / Then
        const shown = await renderPage(undefined, vscode.Uri.file('/docs/index.rst'));
        assert.deepStrictEqual([shown.kind, shown.html], ['message', NO_SERVER_PAGE]);
    });

    test('withPageUpdater: places the script last in the body, naming the document', () => {
        // When
        const html = withPageUpdater('<html><body><p>x</p></body></html>', { document: 'file:///docs/a.rst' });

        // Then
        assert.ok(html.startsWith('<html><body><p>x</p><script>'), html);
        assert.ok(html.endsWith('</script></body></html>'), html);
        assert.ok(html.includes('let current = "file:///docs/a.rst";'), html);
    });

    test('withPageUpdater: no document name can end the script early', () => {
        // When
        const html = withPageUpdater('<p>x</p>', { document: 'file:///docs/</script>.rst' });

        // Then — appended without a body, and the name's `<` escaped
        assert.strictEqual(html.match(/<\/script>/g)?.length, 1, html);
        assert.ok(html.includes('"file:///docs/\\u003c/script>.rst"'), html);
    });

    test('withPageUpdater: names no anchor without one', () => {
        // When
        const html = withPageUpdater('<p>x</p>', { document: 'file:///docs/a.rst' });

        // Then
        assert.ok(html.includes('const fragment = null;'), html);
    });

    test('withPageUpdater: scrolls to the source line given, and to none without one', () => {
        // When
        const at = withPageUpdater('<p>x</p>', { document: 'file:///docs/a.rst', line: 12.5 });
        const without = withPageUpdater('<p>x</p>', { document: 'file:///docs/a.rst' });

        // Then
        assert.ok(at.includes('const line = 12.5;'), at);
        assert.ok(without.includes('const line = null;'), without);
    });

    test('withPageUpdater: reads no placeholder in the document name or the anchor', () => {
        // When — names spelling the script's placeholders
        const html = withPageUpdater('<p>x</p>', { document: 'file:///LINE/SYNC.rst', fragment: 'DOCUMENT' });

        // Then
        assert.ok(html.includes('let current = "file:///LINE/SYNC.rst";'), html);
        assert.ok(html.includes('const fragment = "DOCUMENT";'), html);
        assert.ok(html.includes('const line = null;'), html);
    });

    test('withPageUpdater: loads the scroll sync, the throttle and the marker style', () => {
        // When
        const html = withPageUpdater('<p>x</p>', { document: 'file:///docs/a.rst' });

        // Then
        assert.ok(html.includes(`const sync = ${SCROLL_SYNC}(window, document);`), html);
        assert.ok(html.includes(`const throttled = ${THROTTLED};`), html);
        assert.ok(html.includes('.code-active-line::before'), html);
    });

    test('withPageUpdater: names the anchor the page is shown at, escaped', () => {
        // When
        const html = withPageUpdater('<p>x</p>', { document: 'file:///docs/a.rst', fragment: '</script>install' });

        // Then
        assert.strictEqual(html.match(/<\/script>/g)?.length, 1, html);
        assert.ok(html.includes('const fragment = "\\u003c/script>install";'), html);
    });

    test('isExternalHref: a web or mail address opens in the browser', () => {
        // When
        const answers = ['https://x.org/', 'HTTP://x', 'mailto:a@b.c', 'setup.html', '#top', 'data:x'].map(
            isExternalHref,
        );

        // Then
        assert.deepStrictEqual(answers, [true, true, true, false, false, false]);
    });
});

/** A client answering every `rinx/previewLink` request with `answer`, recording what it was asked. */
function linkClient(answer: PreviewLinkResult | null, asked: [string, PreviewLinkParams][] = []): PreviewLinkClient {
    return {
        sendRequest: async (method, params) => {
            asked.push([method, params]);
            return answer;
        },
    };
}

suite('resolveLink Test Suite', () => {
    const document = vscode.Uri.file('/docs/index.rst');

    test('asks the server where a link into the site leads', async () => {
        // Given
        const asked: [string, PreviewLinkParams][] = [];
        const setup = vscode.Uri.file('/docs/setup.rst').toString();
        const client = linkClient({ kind: 'document', uri: setup, fragment: 'install' }, asked);

        // When
        const action = await resolveLink(client, document, 'setup.html#install');

        // Then
        assert.deepStrictEqual(action, { kind: 'open', uri: setup, fragment: 'install' });
        assert.deepStrictEqual(asked, [
            [PREVIEW_LINK_METHOD, { textDocument: { uri: document.toString() }, href: 'setup.html#install' }],
        ]);
    });

    test('scrolls when the link leads to the page shown', async () => {
        // Given
        const client = linkClient({ kind: 'document', uri: document.toString(), fragment: 'usage' });

        // When / Then
        assert.deepStrictEqual(await resolveLink(client, document, 'index.html#usage'), {
            kind: 'scroll',
            fragment: 'usage',
        });
    });

    test('opens a downloaded file', async () => {
        // Given
        const data = vscode.Uri.file('/docs/data.csv').toString();
        const client = linkClient({ kind: 'file', uri: data });

        // When / Then
        assert.deepStrictEqual(await resolveLink(client, document, '_downloads/data.csv'), {
            kind: 'file',
            uri: data,
        });
    });

    test('does nothing for a link the server finds no source for', async () => {
        // When / Then
        assert.deepStrictEqual(await resolveLink(linkClient(null), document, 'genindex.html'), { kind: 'none' });
    });

    test('does nothing when the server cannot answer, or none runs', async () => {
        // Given
        const failing: PreviewLinkClient = {
            sendRequest: async () => {
                throw new Error('the document is not open');
            },
        };

        // When
        const actions = [
            await resolveLink(failing, document, 'setup.html'),
            await resolveLink(undefined, document, 'setup.html'),
        ];

        // Then
        assert.deepStrictEqual(actions, [{ kind: 'none' }, { kind: 'none' }]);
    });

    test('opens a web address in the browser without asking the server', async () => {
        // Given
        const asked: [string, PreviewLinkParams][] = [];

        // When
        const action = await resolveLink(linkClient(null, asked), document, 'https://docs.python.org/3/#x');

        // Then
        assert.deepStrictEqual(action, { kind: 'external', uri: 'https://docs.python.org/3/#x' });
        assert.deepStrictEqual(asked, []);
    });

    test('ignores a link with any other scheme', async () => {
        // Given
        const asked: [string, PreviewLinkParams][] = [];

        // When
        const action = await resolveLink(linkClient(null, asked), document, 'javascript:alert(1)');

        // Then
        assert.deepStrictEqual(action, { kind: 'none' });
        assert.deepStrictEqual(asked, []);
    });
});

/** A page of `document` holding `html`. */
function pageOf(html: string, document = 'file:///docs/a.rst'): Shown {
    return { kind: 'page', html, document };
}

suite('PageDelivery Test Suite', () => {
    test('the first page is loaded, with the script', () => {
        // When
        const delivery = new PageDelivery().show(pageOf('<body>one</body>'), true);

        // Then
        assert.strictEqual(delivery.action, 'assign');
        assert.ok(delivery.action === 'assign' && delivery.html.includes('acquireVsCodeApi'));
    });

    test('a later page is posted once the loaded one listens', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When / Then
        assert.deepStrictEqual(delivery.show(pageOf('two'), true), {
            action: 'post',
            message: { type: 'page', html: 'two', document: 'file:///docs/a.rst' },
        });
    });

    test('a page arriving while the loaded one starts is posted when it listens', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);

        // When
        const held = delivery.show(pageOf('two'), true);
        const ready = delivery.onReady();

        // Then
        assert.deepStrictEqual(held, { action: 'none' });
        assert.deepStrictEqual(ready, {
            action: 'post',
            message: { type: 'page', html: 'two', document: 'file:///docs/a.rst' },
        });
    });

    test('a message page is loaded without the script, and the next page is loaded again', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When
        const message = delivery.show({ kind: 'message', html: '<h1>No</h1>', document: 'file:///docs/a.rst' }, true);
        const next = delivery.show(pageOf('two'), true);

        // Then
        assert.deepStrictEqual(message, {
            action: 'assign',
            html: '<h1>No</h1>',
            shown: { kind: 'message', html: '<h1>No</h1>', document: 'file:///docs/a.rst' },
        });
        assert.strictEqual(next.action, 'assign');
    });

    test('a page asked for again after a file changed is not shown when it is the same', () => {
        // Given — a page loaded and listening, and one still loading
        const listening = new PageDelivery();
        listening.show(pageOf('one'), true);
        listening.onReady();
        const loading = new PageDelivery();
        loading.show(pageOf('one'), true);

        // When
        const deliveries = [
            listening.showIfChanged({ ...pageOf('one'), line: 3 }, true),
            loading.showIfChanged(pageOf('one'), true),
            loading.onReady(),
        ];

        // Then
        assert.deepStrictEqual(deliveries, [{ action: 'none' }, { action: 'none' }, { action: 'none' }]);
    });

    test('a page asked for again after a file changed is shown when it differs', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When — another page, then the same page of another document
        const edited = delivery.showIfChanged(pageOf('two'), true);
        const other = delivery.showIfChanged(pageOf('two', 'file:///docs/b.rst'), true);

        // Then
        assert.deepStrictEqual(edited, {
            action: 'post',
            message: { type: 'page', html: 'two', document: 'file:///docs/a.rst' },
        });
        assert.strictEqual(other.action, 'post');
    });

    test('the first page asked for after a file changed is loaded', () => {
        // When
        const delivery = new PageDelivery().showIfChanged(pageOf('one'), true);

        // Then
        assert.strictEqual(delivery.action, 'assign');
    });

    test('the panel gaining or losing the focus changes nothing', () => {
        // Given — a loaded page, listening
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When — the focus moves to the editor and back, the panel visible throughout
        const focusChanges = [delivery.onViewState(true), delivery.onViewState(true)];

        // Then — nothing reloads, and the next page is still posted
        assert.deepStrictEqual(focusChanges, [{ action: 'none' }, { action: 'none' }]);
        assert.strictEqual(delivery.show(pageOf('two'), true).action, 'post');
    });

    test('awaits the script of a page being loaded, while the panel is visible', () => {
        // Given
        const delivery = new PageDelivery();
        const awaited = [delivery.awaitsReady];

        // When — a page is loaded, the panel hidden, shown again, and the page ready
        delivery.show(pageOf('one'), true);
        awaited.push(delivery.awaitsReady);
        delivery.onViewState(false);
        awaited.push(delivery.awaitsReady);
        delivery.onViewState(true);
        awaited.push(delivery.awaitsReady);
        delivery.onReady();
        awaited.push(delivery.awaitsReady);

        // Then
        assert.deepStrictEqual(awaited, [false, true, false, true, false]);
    });

    test('awaits no script of a message page, which has none', () => {
        // Given
        const delivery = new PageDelivery();

        // When
        delivery.show({ kind: 'message', html: NO_SERVER_PAGE, document: 'file:///a.rst' }, true);

        // Then
        assert.ok(!delivery.awaitsReady);
    });

    test('a page posted before the panel was hidden is loaded when it is shown again', () => {
        // Given — `webview.html` still holds the first page
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();
        delivery.show(pageOf('two'), true);

        // When
        delivery.onViewState(false);
        const shown = delivery.onViewState(true);

        // Then
        assert.ok(shown.action === 'assign' && shown.html.startsWith('two'), JSON.stringify(shown));
    });

    test('a page shown at an anchor is posted with it', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When / Then
        assert.deepStrictEqual(delivery.show({ ...pageOf('two'), fragment: 'install' }, true), {
            action: 'post',
            message: { type: 'page', html: 'two', document: 'file:///docs/a.rst', fragment: 'install' },
        });
    });

    test("a page shown at the editor's line is posted with it", () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();

        // When / Then
        assert.deepStrictEqual(delivery.show({ ...pageOf('two'), line: 7.25 }, true), {
            action: 'post',
            message: { type: 'page', html: 'two', document: 'file:///docs/a.rst', line: 7.25 },
        });
    });

    test('a page shown at an anchor is loaded at it', () => {
        // When
        const delivery = new PageDelivery().show({ ...pageOf('<body>one</body>'), fragment: 'install' }, true);

        // Then
        assert.ok(
            delivery.action === 'assign' && delivery.html.includes('const fragment = "install";'),
            JSON.stringify(delivery),
        );
    });

    test("a page shown at an anchor and loaded again keeps the reader's place instead", () => {
        // Given — posted at an anchor, then the panel hidden
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();
        delivery.show({ ...pageOf('two'), fragment: 'install' }, true);
        delivery.onViewState(false);

        // When
        const shown = delivery.onViewState(true);

        // Then
        assert.ok(shown.action === 'assign' && shown.html.includes('const fragment = null;'), JSON.stringify(shown));
    });

    test('a hidden panel is assigned its page, and shown again needs nothing more', () => {
        // Given
        const delivery = new PageDelivery();
        delivery.show(pageOf('one'), true);
        delivery.onReady();
        delivery.onViewState(false);

        // When
        const whileHidden = delivery.show(pageOf('two'), false);
        const shown = delivery.onViewState(true);

        // Then
        assert.strictEqual(whileHidden.action, 'assign');
        assert.deepStrictEqual(shown, { action: 'none' });
    });
});

suite('PreviewPanel Test Suite', () => {
    /** The page `body`, whose scripts never run when `blocked`. */
    function documentPage(body: string, blocked: boolean): string {
        const policy = '<meta http-equiv="Content-Security-Policy" content="script-src \'none\'">';
        return `<!DOCTYPE html><html><head>${blocked ? policy : ''}</head><body>${body}</body></html>`;
    }

    /**
     * A client whose pages run no script in the first `stuck` panels, as when
     * VS Code leaves their webviews empty; `opened` counts the panels.
     */
    function clientOfStuckPanels(stuck: number): {
        client: PanelClient;
        asked: Set<string>;
        opened: () => number;
    } {
        const asked = new Set<string>();
        let opened = 0;
        const client: PanelClient = {
            sendRequest: (_method: string, params: PreviewParams | PreviewLinkParams) => {
                asked.add(params.textDocument.uri);
                // A panel first asks while it is being created.
                if (PreviewPanel.currentPanel === undefined) opened += 1;
                const html = documentPage('Shown', opened <= stuck);
                // No link is followed here, but the type is that of both answers.
                return Promise.resolve({ html, kind: 'file' as const, uri: '' });
            },
        };
        return { client, asked, opened: () => opened };
    }

    let directory: string;

    setup(() => {
        directory = fs.mkdtempSync(path.join(os.tmpdir(), 'rinx-preview-'));
    });

    /** Opens a preview with `client`, returning the document it is of. */
    async function openPreview(client: PanelClient): Promise<vscode.TextDocument> {
        const extension = vscode.extensions.getExtension('nachstedt.rinx');
        assert.ok(extension);
        const file = path.join(directory, 'stuck.rst');
        fs.writeFileSync(file, 'Text\n');
        const document = await vscode.workspace.openTextDocument(file);
        await vscode.window.showTextDocument(document);
        PreviewPanel.createOrShow(() => client, extension.extensionUri, 1000);
        return document;
    }

    teardown(async () => {
        PreviewPanel.currentPanel?.dispose();
        await vscode.commands.executeCommand('workbench.action.closeAllEditors');
        fs.rmSync(directory, { recursive: true, force: true });
    });

    test('a page that never loads is shown in a new panel', async () => {
        // Given
        const { client, asked } = clientOfStuckPanels(1);
        const document = await openPreview(client);
        const stuckPanel = PreviewPanel.currentPanel;

        // When
        await waitFor('the page in a new panel', () => PreviewPanel.currentPanel?.html?.includes('Shown'));

        // Then — the same document, though no editor was activated since
        assert.notStrictEqual(PreviewPanel.currentPanel, stuckPanel);
        assert.deepStrictEqual([...asked], [document.uri.toString()]);
    });

    test('a new panel whose page never loads either is replaced in turn', async () => {
        // Given
        const { client, asked, opened } = clientOfStuckPanels(2);
        const document = await openPreview(client);

        // When
        await waitFor(
            () => `the page in the third panel, with ${opened()} opened`,
            () => PreviewPanel.currentPanel?.html?.includes('Shown'),
        );

        // Then
        assert.strictEqual(opened(), 3);
        assert.deepStrictEqual([...asked], [document.uri.toString()]);
    });

    test('a page that loads in no panel does not open panels forever', async () => {
        // Given
        const { client, opened } = clientOfStuckPanels(Infinity);
        await openPreview(client);
        await waitFor('the last panel', () => opened() === 1 + MAX_REPLACEMENTS);
        const last = PreviewPanel.currentPanel;

        // When — longer than each before was given
        await new Promise((resolve) => setTimeout(resolve, 2000));

        // Then
        assert.ok(last);
        assert.strictEqual(PreviewPanel.currentPanel, last);
        assert.strictEqual(opened(), 1 + MAX_REPLACEMENTS);
    });
});
