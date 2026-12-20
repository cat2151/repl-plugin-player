"""Build the plugin host's new catalog beside the old one, and swap them on the main thread."""
from pathlib import Path
import sys

HEADER = 'RemidyAudioPluginHost.hpp'
SOURCE = 'RemidyAudioPluginHost.cpp'

INCLUDES = '#include <memory>\n'
DECLARATION = '        bool replLoadCatalogFromCache();\n'
MEMBERS = '''    private:
        // catalog-swap-on-main: the catalog a scan worker built, until the main thread takes it.
        std::mutex replCatalogMutex;
        std::optional<AudioPluginCatalog> replNextCatalog;
        // The catalogs replaced: an instance being made points at its entry.
        std::vector<AudioPluginCatalog> replRetiredCatalogs;
        void replBuildNextCatalog();
        void replTakeNextCatalog();
    public:
'''
LISTING = '''    for (const auto e : scanning->catalog().getPlugins())
        ret.emplace_back(*e);
'''
LOCKED_LISTING = '''    {
        // catalog-swap-on-main: the worker goes on from what it built.
        std::lock_guard lock(replCatalogMutex);
        const bool next = replNextCatalog && !remidy::EventLoop::runningOnMainThread();
        for (const auto e : (next ? *replNextCatalog : scanning->catalog()).getPlugins())
            ret.emplace_back(*e);
    }
'''
RELOAD = '''void uapmd_plugin_hosting::RemidyAudioPluginHost::reloadPluginCatalogFromCache() {
'''
DEFERRED_RELOAD = '''void uapmd_plugin_hosting::RemidyAudioPluginHost::replBuildNextCatalog() {
    auto tool = uapmd_plugin_hosting::PluginScanTool::create();
    const auto own = tool->formats();
    for (auto* format : scanning->formats())
        if (std::ranges::none_of(own, [format](auto* f) { return f->name() == format->name(); }))
            tool->addFormat(format);
    tool->pluginListCacheFile() = scanning->pluginListCacheFile();
    tool->performPluginScanning(true, uapmd_plugin_hosting::ScanMode::InProcess, false);
    {
        std::lock_guard lock(replCatalogMutex);
        replNextCatalog = std::move(tool->catalog());
    }
    remidy::EventLoop::enqueueTaskOnMainThread([this, lifetime = std::weak_ptr(lifetime_)] {
        if (!lifetime.expired())
            replTakeNextCatalog();
    });
}

void uapmd_plugin_hosting::RemidyAudioPluginHost::replTakeNextCatalog() {
    std::lock_guard lock(replCatalogMutex);
    if (!replNextCatalog)
        return;
    replRetiredCatalogs.push_back(std::move(scanning->catalog()));
    scanning->catalog() = std::move(*replNextCatalog);
    replNextCatalog.reset();
}

''' + RELOAD + '''    // catalog-swap-on-main: the main thread may be reading the catalog.
    if (!remidy::EventLoop::runningOnMainThread()) {
        replBuildNextCatalog();
        return;
    }
'''


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f'anchor must occur once ({text.count(old)}): {old!r}')
    return text.replace(old, new)


def transform(header, source, before, after):
    """`before` and `after` are the paths by which the source includes its header."""
    if 'catalog-swap-on-main' in header + source:
        raise ValueError('source is already patched')
    header = replace_once(header, INCLUDES, INCLUDES + '#include <mutex>\n#include <optional>\n#include <vector>\n')
    header = replace_once(header, DECLARATION, DECLARATION + MEMBERS)
    source = replace_once(source, f'#include "{before}"', f'#include "{after}"\n#include <algorithm>')
    source = replace_once(source, LISTING, LOCKED_LISTING)
    source = replace_once(source, RELOAD, DEFERRED_RELOAD)
    return header, source


def main():
    directory, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3] if len(sys.argv) > 3 else 'unknown'
    try:
        texts = transform(*((directory / name).read_text(encoding='utf-8') for name in (HEADER, SOURCE)),
                          *((place / HEADER).resolve().as_posix() for place in (directory, output)))
        output.mkdir(parents=True, exist_ok=True)
        for name, text in zip((HEADER, SOURCE), texts):
            if not (output / name).exists() or (output / name).read_text(encoding='utf-8') != text:
                (output / name).write_text(text, encoding='utf-8')
    except (OSError, ValueError) as error:
        raise SystemExit(f'catalog-swap-on-main: {directory}: {error}; upstream {revision}; '
                         f'see {Path(__file__).with_name("README.md")}') from error


if __name__ == '__main__':
    main()
