"""DS-02A. Probe the shipped graph and an in-memory I/O-only resize. Linux only."""
import argparse
import hashlib
import resource

LIMIT = 3072 * 1024**2
EXPECTED = "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333"


def probe(change_io):
    import numpy as np
    import onnx
    import onnxruntime as ort
    from paths import target

    path = target("birefnet-lite", "fp32")
    with path.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != EXPECTED:
            raise ValueError("unexpected model hash")
    model = onnx.load(path)
    graph = model.graph
    constants = {n.output[0]: n for n in graph.node if n.op_type == "Constant"}
    reshapes = [n for n in graph.node if n.op_type == "Reshape"]
    fixed = [n for n in reshapes if n.input[1] in constants]
    print("Reshape:", len(reshapes), "with direct Constant:", len(fixed))
    for node in fixed[:3]:
        print(node.name, onnx.numpy_helper.to_array(constants[node.input[1]].attribute[0].t))
    for tensor in (graph.input[0], graph.output[0]):
        dims = tensor.type.tensor_type.shape.dim
        print(tensor.name, [d.dim_value for d in dims])
        if change_io:
            dims[2].dim_value = dims[3].dim_value = 512
    src = model.SerializeToString() if change_io else str(path)
    del fixed, reshapes, constants, graph, model
    options = ort.SessionOptions()
    options.intra_op_num_threads = 2
    options.inter_op_num_threads = 1
    options.enable_cpu_mem_arena = False
    options.log_severity_level = 4
    stage = "load"
    try:
        sess = ort.InferenceSession(src, options, providers=["CPUExecutionProvider"])
        stage = "inference"
        pred = sess.run(None, {"input_image": np.zeros((1, 3, 512, 512), np.float32)})
        print("output shape:", pred[0].shape)
    except Exception as exc:
        print(stage, type(exc).__name__, str(exc)[:1000])
        return 1
    return 0


if __name__ == "__main__":
    soft, hard = resource.getrlimit(resource.RLIMIT_AS)
    limit = min(x for x in (soft, hard, LIMIT) if x != resource.RLIM_INFINITY)
    resource.setrlimit(resource.RLIMIT_AS, (limit, limit))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--change-io", action="store_true")
    code = probe(parser.parse_args().change_io)
    print("peak RSS MiB:", round(resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024))
    raise SystemExit(code)
