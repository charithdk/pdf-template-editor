using System.Reflection;
using System.Runtime.CompilerServices;

namespace PdfTemplateEngine.Tests;

public class EngineTest
{
    /// <summary>The engine was converted with another version of .NET than the one that runs it.</summary>
    [Fact]
    public void All_methods_work_with_this_version_of_NET()
    {
        const BindingFlags all = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public
            | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;
        var types = Assembly.Load("PdfTemplateEngine.Wasm").GetTypes();
        var methods = types.SelectMany(type => type.GetMethods(all).Concat<MethodBase>(type.GetConstructors(all))).ToList();
        foreach (var method in methods)
        {
            RuntimeHelpers.PrepareMethod(method.MethodHandle);
        }
        Assert.InRange(methods.Count, 1000, int.MaxValue);
    }
}
