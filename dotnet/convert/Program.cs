// Turns engine.wasm into a .NET assembly, so that the library runs wherever .NET does and has no native code:
//   dotnet run --project dotnet/convert <engine.wasm> <the .dll to write>
//
// The package WebAssembly does most of the work. What it makes is then changed, so that the engine starts faster, engines
// in several threads don't slow each other down, and nothing is there that the library doesn't use.
using Mono.Cecil;
using Mono.Cecil.Cil;
using WebAssembly.Runtime;

string[] exports =
    ["engine_alloc", "engine_free", "engine_failure", "open_file", "info", "render", "check_data", "review"];
var name = Path.GetFileNameWithoutExtension(args[1]);

using var converted = Convert();
using var assembly = AssemblyDefinition.ReadAssembly(converted);
var module = assembly.MainModule;
var engine = module.GetType(name, "EngineModule");
FillTableDirectly();
CallFunctionsDirectly();
RemoveWhatNobodyUses();
BelongToTheLibrary();
assembly.Write(args[1], new WriterParameters { DeterministicMvid = true, Timestamp = 0 });
Console.WriteLine($"{args[1]}: {new FileInfo(args[1]).Length / 1e6:F2} MB");

Stream Convert()
{
    using var wasm = File.OpenRead(args[0]);
    var result = new MemoryStream();
    Compile.CreatePersistedAssembly(
        wasm,
        new(typeof(object).Assembly, typeof(UnmanagedMemory).Assembly, new(name), $"{name}.dll")
        {
            TypeName = $"{name}.EngineModule",
        }).Save(result);
    result.Position = 0;
    return result;
}

// The constructor makes a delegate for each function, in case that some code asks for one. That took a third of a second.
// Only the functions in the table need one.
void FillTableDirectly()
{
    var body = engine.Methods.Single(method => method.IsConstructor).Body;
    var list = engine.Fields.Single(field => field.Name.EndsWith(" FunctionReferences"));
    var code = body.Instructions.ToList();

    // Each is made like this: ldc.i4 <its number>, ldarg.0, ldftn <the function>, newobj <the delegate>, stelem.ref
    var functions = code.Where(step => step.OpCode == OpCodes.Ldftn).ToDictionary(step => Number(step.Previous.Previous));
    var end = code.FindIndex(step => step.OpCode == OpCodes.Stfld && step.Operand == list);
    var start = code.FindLastIndex(end, step => step.OpCode == OpCodes.Newarr) - 1;
    code.RemoveRange(start, end - start + 1);

    // They are used like this: ldarg.0, ldfld <the list>, ldc.i4 <the number>, ldelem.ref
    foreach (var use in code.Where(step => step.Operand == list).ToList())
    {
        var (index, element) = (use.Next, use.Next.Next);
        var function = functions[Number(index)];
        (use.OpCode, use.Operand) = (OpCodes.Ldftn, function.Operand);
        (element.OpCode, element.Operand) = (OpCodes.Newobj, function.Next.Operand);
        code.Remove(index);
    }
    Replace(body, code);
}

// Calls through the table compare the types of the functions, with a list that is there for all engines together. The
// types of the delegates say the same.
void CallFunctionsDirectly()
{
    var checks = 0;
    foreach (var body in engine.Methods.Where(method => method.HasBody).Select(method => method.Body))
    {
        var code = body.Instructions.ToList();
        var check = code.FindIndex(step => step.Operand is MethodReference { Name: "CheckIndirectCallTypeCached" });
        if (check < 0) continue;
        // Before it, there are: dup, ldarg, ldfld <all types>, ldc.i4 <the number of the type>, ldelem.ref, ldsflda <the list>
        if (code[check - 6].OpCode != OpCodes.Dup) throw new InvalidOperationException("Calls look different now.");
        code.RemoveRange(check - 6, 7);
        Replace(body, code);
        checks++;
    }
    if (checks == 0) throw new InvalidOperationException("There are no calls through the table.");
}

void RemoveWhatNobodyUses()
{
    var methods = new HashSet<MethodDefinition>();
    var fields = new HashSet<FieldDefinition>();
    var open = new Stack<MethodDefinition>(engine.Methods.Where(method =>
        method.IsConstructor || method.Name is "Dispose" or "get_memory" || exports.Contains(method.Name)));
    while (open.TryPop(out var method))
    {
        if (!methods.Add(method)) continue;
        foreach (var step in method.Body.Instructions)
        {
            if (step.Operand is MethodDefinition other) open.Push(other);
            if (step.Operand is FieldDefinition field) fields.Add(field);
        }
    }
    Keep(engine.Methods, methods);
    Keep(engine.Fields, fields);
}

// Only the library sees it, and it needs no other version of .NET than the library.
void BelongToTheLibrary()
{
    var core = module.AssemblyReferences.Single(reference => reference.Name == "System.Private.CoreLib");
    (core.Name, core.Version) = ("System.Runtime", new(8, 0, 0, 0));
    core.PublicKey = null;
    core.PublicKeyToken = [0xb0, 0x3f, 0x5f, 0x7f, 0x11, 0xd5, 0x0a, 0x3a];

    engine.IsPublic = false;
    var type = new TypeReference("System.Runtime.CompilerServices", "InternalsVisibleToAttribute", module, core);
    var text = module.TypeSystem.String;
    var constructor = new MethodReference(".ctor", module.TypeSystem.Void, type) { HasThis = true, Parameters = { new(text) } };
    assembly.CustomAttributes.Add(new(constructor) { ConstructorArguments = { new(text, Path.GetFileNameWithoutExtension(name)) } });
}

static int Number(Instruction step) => step.OpCode.Code switch
{
    Code.Ldc_I4 => (int)step.Operand,
    Code.Ldc_I4_S => (sbyte)step.Operand,
    >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => step.OpCode.Code - Code.Ldc_I4_0,
    _ => throw new InvalidOperationException($"{step} isn't a number."),
};

static void Replace(MethodBody body, List<Instruction> code)
{
    var targets = code.SelectMany(step => step.Operand is Instruction one ? [one] : step.Operand as Instruction[] ?? []);
    if (targets.Except(code).Any()) throw new InvalidOperationException($"{body.Method} jumps to code that is gone.");
    body.Instructions.Clear();
    foreach (var step in code) body.Instructions.Add(step);
}

static void Keep<T>(ICollection<T> all, HashSet<T> used)
{
    var kept = all.Where(used.Contains).ToList();
    all.Clear();
    foreach (var one in kept) all.Add(one);
}
