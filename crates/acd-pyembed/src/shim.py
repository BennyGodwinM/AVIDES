"""Glue run inside the embedded interpreter. Mirrors `python -m acd_mdo --stdin` without a child process."""
import json
import sys


def run_request(text, engine_dir):
    if engine_dir and engine_dir not in sys.path:
        sys.path.insert(0, engine_dir)
    import warnings

    warnings.simplefilter("ignore")
    from acd_mdo.optimize import MdoError, run
    from acd_mdo.project import ProjectError, request

    data = json.loads(text)
    # No fork/spawn on iOS: force the serial path of optimize.run_jobs (the pool is only an optimisation).
    data.setdefault("options", {})["workers"] = 1
    try:
        p, opts = request(data)
        result = run(p, opts, data.get("reference"))
        if data.get("summary"):
            from acd_mdo.report import summary

            result["summary_text"] = summary(result, data.get("units"))
    except (ProjectError, MdoError, ValueError, KeyError) as e:
        return json.dumps({"error": str(e)})
    return json.dumps(result)


def versions():
    import numpy
    import openmdao
    import scipy

    return json.dumps(
        {"python": sys.version.split()[0], "platform": sys.platform, "numpy": numpy.__version__, "scipy": scipy.__version__, "openmdao": openmdao.__version__}
    )
