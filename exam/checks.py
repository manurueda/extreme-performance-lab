"""The list of what is asked, in its order. Each check has the sentence that it comes from, as it is written there."""

PETITION, FORMAT, ARCHITECTURE = "peticion.md", "formato.md", "docs/architecture.md"
CHECKS = []


def check(source, sentence):
    """Puts a check in the list. It gets an `Asking`, and what it does not like goes in there."""

    def keep(function):
        CHECKS.append((source, sentence, function))
        return function

    return keep
