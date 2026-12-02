"""Resolve both plugin and built-in endpoints when replaying graph connections."""
from pathlib import Path
import sys

REVISION = "277aa85468795267d6cf64953af587ea18c7f653"
ORIGINAL = """            auto resolveEndpoint = [this, trackReferenceId](
                                       auto& endpoint) {
                if (endpoint.type
                    != uapmd_graph::AudioPluginGraphEndpointType::Plugin)
                    return true;
                endpoint.instance_id = resolvePluginInstanceId(
                    trackReferenceId,
                    endpoint.node_id);
                return endpoint.instance_id >= 0;
            };"""
REPLACEMENT = """            auto resolveEndpoint = [track](auto& endpoint) {
                if (endpoint.type
                    != uapmd_graph::AudioPluginGraphEndpointType::Plugin)
                    return true;
                // The graph uses Plugin endpoints for both plugins and built-in nodes.
                auto* node = track->graph().getNode(endpoint.node_id);
                if (!node)
                    return false;
                auto* plugin = dynamic_cast<uapmd_graph::AudioPluginNode*>(node);
                endpoint.instance_id = plugin ? plugin->instanceId() : -1;
                return true;
            };"""


def transform(source):
    count = source.count(ORIGINAL)
    if count != 1:
        raise ValueError(f"expected one graph endpoint resolver, found {count}")
    return source.replace(ORIGINAL, REPLACEMENT)


def main():
    source, output = map(Path, sys.argv[1:3])
    revision = sys.argv[3] or "unknown"
    try:
        patched = transform(source.read_text(encoding="utf-8"))
        output.parent.mkdir(parents=True, exist_ok=True)
        if not output.exists() or output.read_text(encoding="utf-8") != patched:
            output.write_text(patched, encoding="utf-8")
    except (OSError, ValueError) as error:
        sys.exit(f"graph-endpoint-resolution: {source}: {error}; upstream {revision} "
                 f"(validated {REVISION}); see {Path(__file__).with_name('README.md')}")


if __name__ == "__main__":
    main()
