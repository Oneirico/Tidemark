def load(path):
    # ruleid: tidemark.log-and-default-py
    try:
        return read(path)
    except Exception as e:
        log.warning("could not read %s: %s", path, e)
        return None


def load_strict(path):
    # ok: tidemark.log-and-default-py
    try:
        return read(path)
    except Exception as e:
        log.error("could not read %s: %s", path, e)
        raise


def parse(text):
    # ok: tidemark.log-and-default-py
    try:
        return int(text)
    except ValueError:
        log.debug("not a number: %s", text)
        return None
