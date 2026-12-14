#include "check.h"
#include <winrt/CompositionChain.h>
#include <winrt/Windows.Foundation.h>

using namespace winrt;
using namespace CompositionChain;

static int32_t derived_instances;

static void check_instances(int32_t count) {
    check(Base::Instances() == count);
    check(Middle::MiddleInstances() == count);
}

// Overrides `Middle`'s `Title`, and `Base`'s `Name` by calling `Middle`'s override.
struct Derived : MiddleT<Derived> {
    Derived(int32_t value) : MiddleT(value) {
        ++derived_instances;
    }

    ~Derived() {
        --derived_instances;
    }

    hstring Title() {
        return L"Cpp";
    }

    hstring Name() {
        return L"Cpp:" + MiddleT::Name();
    }
};

// Derives without overriding anything.
struct Plain : MiddleT<Plain> {
    Plain() : MiddleT(2) {}
};

void test() {
    check_instances(0);

    {
        Middle middle(5);
        check(middle.Value() == 5);
        check(middle.Describe() == L"Middle:Base(5)");
        check(middle.Greet() == L"Middle: Middle:Base(5)");
        check(middle.as<IBaseOverrides>().Name() == L"Middle:Base");
        check_instances(1);
    }

    check_instances(0);

    {
        auto derived = make_self<Derived>(7);
        Middle middle = *derived;

        // Overrides at each level dispatch through the outermost object.
        check(middle.Describe() == L"Cpp:Middle:Base(7)");
        check(middle.Greet() == L"Cpp: Cpp:Middle:Base(7)");

        // QueryInterface reaches every level, with one identity.
        Base base = middle;
        check(base.Value() == 7);
        check(base.as<IBaseOverrides>().Name() == L"Cpp:Middle:Base");
        check(base.as<IMiddleOverrides>().Title() == L"Cpp");
        check(base.as<Windows::Foundation::IUnknown>() == derived.as<Windows::Foundation::IUnknown>());

        check_instances(1);
        check(derived_instances == 1);
    }

    check_instances(0);
    check(derived_instances == 0);

    {
        Middle middle = make<Plain>();
        check(middle.Greet() == L"Middle: Middle:Base(2)");
        check_instances(1);
    }

    check_instances(0);

    // Negative values fail in `Base`'s factory and values over 100 in `Middle`'s. The derived
    // constructor never runs, so only the component's counts observe the failure.
    for (int32_t value : {-1, 101}) {
        try {
            Middle middle(value);
            check(false);
        } catch (hresult_invalid_argument const&) {
        }

        check_instances(0);

        try {
            make<Derived>(value);
            check(false);
        } catch (hresult_invalid_argument const&) {
        }

        check_instances(0);
    }
}