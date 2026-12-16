using System;
using System.Runtime.CompilerServices;
using System.Threading;
using CompositionChain;
using static Harness;

// Overrides `Middle`'s `Title`, and `Base`'s `Name` by calling `Middle`'s override.
class Derived : Middle
{
    public static int Live;

    public Derived(int value) : base(value)
    {
        Interlocked.Increment(ref Live);
    }

    ~Derived()
    {
        Interlocked.Decrement(ref Live);
    }

    protected override string Title() => "Cs";

    protected override string Name() => "Cs:" + base.Name();
}

// Derives without overriding anything.
class Plain : Middle
{
    public Plain() : base(2)
    {
    }
}

// Negative values fail in `Base`'s factory and values over 100 in `Middle`'s.
class Failing : Middle
{
    public Failing(int value) : base(value)
    {
    }
}

public static class Client
{
    public static void Test()
    {
        CheckInstances(0);

        // Runs first, while no other objects are waiting to be finalized.
        CheckFailure();
        CheckMiddle();
        CheckDerived();
        CheckPlain();

        // The C# objects release the native objects when they are finalized.
        Collect();
        CheckInstances(0);
        Check(Derived.Live == 0);
    }

    static void CheckInstances(int count)
    {
        Check(Base.Instances == count);
        Check(Middle.MiddleInstances == count);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void CheckMiddle()
    {
        var middle = new Middle(5);
        Check(middle.Value == 5);
        Check(middle.Describe() == "Middle:Base(5)");
        Check(middle.Greet() == "Middle: Middle:Base(5)");
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void CheckDerived()
    {
        var derived = new Derived(7);
        Base base_ = derived;

        // Overrides at each level dispatch through the outermost object.
        Check(base_.Value == 7);
        Check(base_.Describe() == "Cs:Middle:Base(7)");
        Check(derived.Greet() == "Cs: Cs:Middle:Base(7)");
        Check(Derived.Live == 1);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void CheckPlain()
    {
        var plain = new Plain();
        Check(plain.Greet() == "Middle: Middle:Base(2)");
    }

    // The derived constructor never runs, so only the component's counts observe the failure.
    static void CheckFailure()
    {
        foreach (var value in new[] { -1, 101 })
        {
            try
            {
                new Middle(value);
                Check(false);
            }
            catch (ArgumentException)
            {
            }

            CheckInstances(0);

            try
            {
                new Failing(value);
                Check(false);
            }
            catch (ArgumentException)
            {
            }

            CheckInstances(0);
        }
    }

    static void Collect()
    {
        for (var i = 0; i < 2; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
        }
    }
}