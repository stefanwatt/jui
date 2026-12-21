# Workbench helper library

`workbench-json.jar` is a tiny, self-contained JSON serializer/parser used by the
Workbench dogfood app through `jui.toml`:

```toml
[java]
classpath = ["libs/*.jar"]
```

The Java source is kept next to this README as `JsonCodec.java.txt` (the `.txt`
suffix keeps `jui compile` / `jui dev` from compiling it as an app source file;
the app imports the packaged class from the JAR instead). Rebuild the JAR with:

```sh
./scripts/build_workbench_lib.sh
```

or manually:

```sh
tmp=$(mktemp -d)
mkdir -p "$tmp/src/workbench/json" "$tmp/classes"
cp examples/workbench/libs/JsonCodec.java.txt "$tmp/src/workbench/json/JsonCodec.java"
javac --release 25 -d "$tmp/classes" "$tmp/src/workbench/json/JsonCodec.java"
jar --create --file examples/workbench/libs/workbench-json.jar -C "$tmp/classes" .
```
