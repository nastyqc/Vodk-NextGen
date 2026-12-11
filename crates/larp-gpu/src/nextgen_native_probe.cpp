// Development-only DirectStorage capability probe. No game-path calls.
// Queue creation and support queries adapted from the C66 native bridge.
#include <windows.h>
#include <d3d12.h>
#include <dstorage.h>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;

struct ProbeResult {
    HRESULT factory;
    HRESULT gdeflate;
    HRESULT zstd;
    UINT32 gdeflate_support;
    UINT32 zstd_support;
    UINT32 gdeflate_gpu;
    UINT32 zstd_gpu;
};

static HRESULT probe_queue(IDStorageFactory1* factory, ID3D12Device* device,
    DSTORAGE_COMPRESSION_FORMAT format, UINT32* support, UINT32* gpu) {
    DSTORAGE_QUEUE_DESC1 desc{};
    desc.SourceType = DSTORAGE_REQUEST_SOURCE_FILE;
    desc.Capacity = 128;
    desc.Priority = DSTORAGE_PRIORITY_LOW;
    desc.Name = "NextGen R30 capability probe";
    desc.Device = device;
    desc.CompressionFormat = format;
    ComPtr<IDStorageQueue2> queue;
    const HRESULT hr = factory->CreateQueue1(&desc, IID_PPV_ARGS(&queue));
    if (FAILED(hr)) return hr;
    *support = static_cast<UINT32>(queue->GetCompressionSupport(format));
    *gpu = *support & (DSTORAGE_COMPRESSION_SUPPORT_GPU_OPTIMIZED |
        DSTORAGE_COMPRESSION_SUPPORT_GPU_FALLBACK);
    queue->Close();
    return S_OK;
}

extern "C" HRESULT __cdecl nextgen_probe_dstorage(ID3D12Device* device,
    const WCHAR* dll_path, ProbeResult* result) {
    if (!device || !dll_path || !result) return E_INVALIDARG;
    *result = {};
    result->factory = result->gdeflate = result->zstd = E_PENDING;
    // Explicit absolute path from the test; no current-directory search.
    // Keep the module loaded until this isolated test process exits.
    HMODULE dll = LoadLibraryExW(dll_path, nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) return HRESULT_FROM_WIN32(GetLastError());
    auto get_factory = reinterpret_cast<decltype(&DStorageGetFactory)>(
        GetProcAddress(dll, "DStorageGetFactory"));
    if (!get_factory) return HRESULT_FROM_WIN32(GetLastError());
    ComPtr<IDStorageFactory> base;
    HRESULT hr = get_factory(IID_PPV_ARGS(&base));
    result->factory = hr;
    if (FAILED(hr)) return hr;
    ComPtr<IDStorageFactory1> factory;
    hr = base.As(&factory);
    result->factory = hr;
    if (FAILED(hr)) return hr;
    result->gdeflate = probe_queue(factory.Get(), device,
        DSTORAGE_COMPRESSION_FORMAT_GDEFLATE, &result->gdeflate_support, &result->gdeflate_gpu);
    result->zstd = probe_queue(factory.Get(), device,
        DSTORAGE_COMPRESSION_FORMAT_ZSTD, &result->zstd_support, &result->zstd_gpu);
    return S_OK;
}

// R31 isolated transfer validation, derived from the C66 bridge's queue/status pattern.
#include <cstring>
#include <atomic>
#include <new>
#include <cstdio>
#include <objbase.h>
#pragma comment(lib, "ole32.lib")

static HRESULT transfer_impl(ID3D12Device* device,
    const WCHAR* dll_path, const WCHAR* file_path, const void* expected,
    UINT32 raw_size, UINT32 stored_size, UINT32 codec, UINT32* support, bool texture_test,
    ID3D12Resource** ready = nullptr) {
    if (ready) *ready = nullptr;
    if (!device || !expected || !raw_size || !stored_size || !support) return E_INVALIDARG;
    *support = 0;
    struct ComScope { HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        ~ComScope() { if (SUCCEEDED(hr)) CoUninitialize(); } } com;
    if (FAILED(com.hr)) return com.hr;
    // Runtime uses only the executable-adjacent DLL, retained once for the process.
    HMODULE dll = nullptr;
    if (ready) {
        static HMODULE runtime = LoadLibraryExW(dll_path, nullptr,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        dll = runtime;
    } else {
        dll = LoadLibraryExW(dll_path, nullptr,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    if (!dll) return E_FAIL;
    auto get_factory = reinterpret_cast<decltype(&DStorageGetFactory)>(GetProcAddress(dll, "DStorageGetFactory"));
    if (!get_factory) return E_NOINTERFACE;
    ComPtr<IDStorageFactory> base;
    ComPtr<IDStorageFactory1> factory;
    ComPtr<IDStorageFile> file;
    ComPtr<IDStorageQueue2> queue;
    ComPtr<IDStorageStatusArray> status;
    ComPtr<ID3D12Resource> gpu, readback, texture;
    ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12CommandQueue> copy;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    #define R31_CHECK(expr) do { HRESULT h = (expr); if (FAILED(h)) { std::printf("R31_FAILED %s hr=0x%08lX\n", #expr, (unsigned long)h); std::fflush(stdout); return h; } } while(0)
    R31_CHECK(get_factory(IID_PPV_ARGS(&base)));
    R31_CHECK(base.As(&factory));
    R31_CHECK(factory->OpenFile(file_path, IID_PPV_ARGS(&file)));
    DSTORAGE_QUEUE_DESC1 q{};
    q.SourceType = DSTORAGE_REQUEST_SOURCE_FILE;
    q.Capacity = 128;
    q.Priority = DSTORAGE_PRIORITY_NORMAL;
    q.Name = "NextGen R31 isolated transfer";
    q.Device = device;
    if (codec > 2) return E_INVALIDARG;
    const auto format = codec == 0 ? DSTORAGE_COMPRESSION_FORMAT_NONE :
        (codec == 1 ? DSTORAGE_COMPRESSION_FORMAT_GDEFLATE : DSTORAGE_COMPRESSION_FORMAT_ZSTD);
    q.CompressionFormat = format;
    R31_CHECK(factory->CreateQueue1(&q, IID_PPV_ARGS(&queue)));
    struct CloseQueue { IDStorageQueue2* q; ~CloseQueue() { q->Close(); } } close{queue.Get()};
    *support = static_cast<UINT32>(queue->GetCompressionSupport(format));
    if (format != DSTORAGE_COMPRESSION_FORMAT_NONE && !(*support & (DSTORAGE_COMPRESSION_SUPPORT_GPU_OPTIMIZED | DSTORAGE_COMPRESSION_SUPPORT_GPU_FALLBACK))) return E_NOTIMPL;
    R31_CHECK(factory->CreateStatusArray(1, "R31", IID_PPV_ARGS(&status)));
    D3D12_RESOURCE_DESC desc{};
    desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
    desc.Width = raw_size; desc.Height = 1; desc.DepthOrArraySize = 1;
    desc.MipLevels = 1; desc.SampleDesc.Count = 1; desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
    D3D12_HEAP_PROPERTIES heap{};
    heap.Type = D3D12_HEAP_TYPE_DEFAULT; heap.CreationNodeMask = heap.VisibleNodeMask = 1;
    R31_CHECK(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, nullptr, IID_PPV_ARGS(&gpu)));
    heap.Type = D3D12_HEAP_TYPE_READBACK;
    R31_CHECK(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&readback)));
    R31_CHECK(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)));
    D3D12_COMMAND_QUEUE_DESC cq{}; cq.Type = D3D12_COMMAND_LIST_TYPE_COPY;
    R31_CHECK(device->CreateCommandQueue(&cq, IID_PPV_ARGS(&copy)));
    R31_CHECK(device->CreateCommandAllocator(cq.Type, IID_PPV_ARGS(&allocator)));
    R31_CHECK(device->CreateCommandList(0, cq.Type, allocator.Get(), nullptr, IID_PPV_ARGS(&list)));
    if (texture_test) {
        // 256x256 RGBA8: 1024 byte pitch, no row padding, one subresource.
        if (raw_size != 262144) return E_INVALIDARG;
        D3D12_RESOURCE_DESC td{};
        td.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        td.Width = 256; td.Height = 256; td.DepthOrArraySize = 1;
        td.MipLevels = 1; td.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        td.SampleDesc.Count = 1; td.Layout = D3D12_TEXTURE_LAYOUT_UNKNOWN;
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT fp{};
        UINT rows = 0; UINT64 row_bytes = 0, total = 0;
        device->GetCopyableFootprints(&td, 0, 1, 0, &fp, &rows, &row_bytes, &total);
        if (total != raw_size || rows != 256 || row_bytes != 1024 ||
            fp.Footprint.RowPitch != 1024 || fp.Offset != 0) return E_FAIL;
        heap.Type = D3D12_HEAP_TYPE_DEFAULT;
        R31_CHECK(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &td,
            D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&texture)));
        D3D12_TEXTURE_COPY_LOCATION src{};
        src.pResource = gpu.Get(); src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        src.PlacedFootprint = fp;
        D3D12_TEXTURE_COPY_LOCATION tex{};
        tex.pResource = texture.Get(); tex.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        tex.SubresourceIndex = 0;
        list->CopyTextureRegion(&tex, 0, 0, 0, &src, nullptr);
        D3D12_RESOURCE_BARRIER barrier{};
        barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
        barrier.Transition.pResource = texture.Get();
        barrier.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
        barrier.Transition.StateBefore = D3D12_RESOURCE_STATE_COPY_DEST;
        barrier.Transition.StateAfter = D3D12_RESOURCE_STATE_COPY_SOURCE;
        list->ResourceBarrier(1, &barrier);
        src.pResource = readback.Get();
        list->CopyTextureRegion(&src, 0, 0, 0, &tex, nullptr);
    } else {
        list->CopyBufferRegion(readback.Get(), 0, gpu.Get(), 0, raw_size);
    }
    R31_CHECK(list->Close());
    DSTORAGE_REQUEST req{};
    req.Options.SourceType = DSTORAGE_REQUEST_SOURCE_FILE;
    req.Options.DestinationType = DSTORAGE_REQUEST_DESTINATION_BUFFER;
    req.Options.CompressionFormat = format;
    req.Source.File.Source = file.Get(); req.Source.File.Size = stored_size;
    req.Destination.Buffer.Resource = gpu.Get(); req.Destination.Buffer.Size = raw_size;
    req.UncompressedSize = raw_size;
    queue->EnqueueRequest(&req); queue->EnqueueStatus(status.Get(), 0);
    queue->EnqueueSignal(fence.Get(), 1); queue->Submit();
    // The host script kills this isolated process on timeout; never release pending GPU objects early.
    while (fence->GetCompletedValue() < 1) Sleep(1);
    R31_CHECK(device->GetDeviceRemovedReason());
    if (!status->IsComplete(0)) return E_FAIL;
    R31_CHECK(status->GetHResult(0));
    ID3D12CommandList* lists[] = {list.Get()};
    copy->ExecuteCommandLists(1, lists);
    HRESULT signal = copy->Signal(fence.Get(), 2);
    if (FAILED(signal)) {
        std::printf("R31 copy signal failed\n"); std::fflush(stdout);
        if (ready) {
            // Submission may still reference these objects. Fail closed and
            // retain them until process exit rather than releasing live GPU memory.
            // The caller disables this one worker on any native failure.
            copy.Detach(); allocator.Detach(); list.Detach(); fence.Detach();
            gpu.Detach(); readback.Detach(); texture.Detach();
            return signal;
        }
        TerminateProcess(GetCurrentProcess(), 2);
    }
    while (fence->GetCompletedValue() < 2) Sleep(1);
    R31_CHECK(device->GetDeviceRemovedReason());
    D3D12_RANGE range{0, raw_size}; void* mapped = nullptr;
    R31_CHECK(readback->Map(0, &range, &mapped));
    bool equal = std::memcmp(mapped, expected, raw_size) == 0;
    D3D12_RANGE empty{0,0}; readback->Unmap(0, &empty);
    #undef R31_CHECK
    if (!equal) return HRESULT_FROM_WIN32(ERROR_CRC);
    if (ready) *ready = gpu.Detach();
    return S_OK;
}

extern "C" HRESULT __cdecl nextgen_transfer_test(ID3D12Device* device,
    const WCHAR* dll, const WCHAR* file, const void* expected, UINT32 raw_size,
    UINT32 stored_size, UINT32 codec, UINT32* support) {
    return transfer_impl(device, dll, file, expected, raw_size, stored_size, codec, support, false);
}

extern "C" HRESULT __cdecl nextgen_texture_test(ID3D12Device* device,
    const WCHAR* dll, const WCHAR* file, const void* expected, UINT32 raw_size,
    UINT32 stored_size, UINT32 codec, UINT32* support) {
    return transfer_impl(device, dll, file, expected, raw_size, stored_size, codec, support, true);
}

// Test-only fixture generation, using the SDK codec as in C66.
#include <vector>
extern "C" HRESULT __cdecl nextgen_make_gdeflate(const WCHAR* dll_path,
    const WCHAR* output, const void* raw, UINT32 raw_size) {
    if (!dll_path || !output || !raw || !raw_size) return E_INVALIDARG;
    struct ComScope { HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
        ~ComScope() { if (SUCCEEDED(hr)) CoUninitialize(); } } com;
    if (FAILED(com.hr)) return com.hr;
    static HMODULE dll = LoadLibraryExW(dll_path, nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) return HRESULT_FROM_WIN32(GetLastError());
    auto create = reinterpret_cast<decltype(&DStorageCreateCompressionCodec)>(
        GetProcAddress(dll, "DStorageCreateCompressionCodec"));
    if (!create) return E_NOINTERFACE;
    ComPtr<IDStorageCompressionCodec> codec;
    HRESULT hr = create(DSTORAGE_COMPRESSION_FORMAT_GDEFLATE, 1, IID_PPV_ARGS(&codec));
    if (FAILED(hr)) return hr;
    try {
        size_t cap = codec->CompressBufferBound(raw_size), written = 0;
        if (!cap || cap > 16 * 1024 * 1024) return E_FAIL;
        std::vector<unsigned char> bytes(cap);
        hr = codec->CompressBuffer(raw, raw_size, DSTORAGE_COMPRESSION_FASTEST,
            bytes.data(), cap, &written);
        if (FAILED(hr)) return hr;
        if (!written || written > cap) return E_FAIL;
        HANDLE file = CreateFileW(output, GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL, nullptr);
        if (file == INVALID_HANDLE_VALUE) return HRESULT_FROM_WIN32(GetLastError());
        DWORD n = 0;
        BOOL ok = WriteFile(file, bytes.data(), static_cast<DWORD>(written), &n, nullptr);
        DWORD error = ok ? ERROR_WRITE_FAULT : GetLastError();
        CloseHandle(file);
        return ok && n == written ? S_OK : HRESULT_FROM_WIN32(error);
    } catch (...) { return E_OUTOFMEMORY; }
}

// R33: cap native committed buffers across worker, ready cache, queued copy,
// and fence retirement. The tag lives on the actual D3D12 resource.
static std::atomic<UINT64> nextgen_cache_live{0};
static constexpr UINT64 NEXTGEN_LIVE_CAP = 16ULL << 20;
static const GUID NEXTGEN_BUDGET_TAG = {0x9db201c7,0xb6a0,0x4bc5,{0x83,0x31,0x42,0x59,0x72,0x9e,0x19,0x3a}};
class NextGenBudgetTag final : public IUnknown {
    std::atomic<ULONG> refs{1};
    const UINT64 bytes;
public:
    explicit NextGenBudgetTag(UINT64 n) : bytes(n) {}
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (!IsEqualIID(iid, __uuidof(IUnknown))) return E_NOINTERFACE;
        *out = static_cast<IUnknown*>(this); AddRef(); return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG n = --refs;
        if (!n) { nextgen_cache_live.fetch_sub(bytes); delete this; }
        return n;
    }
};
extern "C" UINT64 __cdecl nextgen_cache_live_bytes() {
    return nextgen_cache_live.load();
}
static HRESULT cache_read_impl(ID3D12Device* device,
    const WCHAR* dll, const WCHAR* file, const void* expected, UINT32 size,
    UINT32 stored, UINT32 codec, ID3D12Resource** ready) {
    if (!ready) return E_POINTER;
    *ready = nullptr;
    if (!device || !dll || !file || !expected || size < (64U << 10) || size > (4U << 20)) return E_INVALIDARG;
    D3D12_RESOURCE_DESC desc{};
    desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
    desc.Width = size; desc.Height = 1; desc.DepthOrArraySize = 1;
    desc.MipLevels = 1; desc.SampleDesc.Count = 1; desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
    const UINT64 charged = device->GetResourceAllocationInfo(0, 1, &desc).SizeInBytes;
    if (!charged || charged > NEXTGEN_LIVE_CAP) return E_OUTOFMEMORY;
    UINT64 live = nextgen_cache_live.load();
    do {
        if (live > NEXTGEN_LIVE_CAP - charged) return E_OUTOFMEMORY;
    } while (!nextgen_cache_live.compare_exchange_weak(live, live + charged));
    auto* tag = new (std::nothrow) NextGenBudgetTag(charged);
    if (!tag) { nextgen_cache_live.fetch_sub(charged); return E_OUTOFMEMORY; }
    ComPtr<ID3D12Resource> gpu;
    UINT32 support = 0;
    HRESULT hr = transfer_impl(device, dll, file, expected, size, stored, codec, &support, false,
        gpu.GetAddressOf());
    if (SUCCEEDED(hr) && gpu) hr = gpu->SetPrivateDataInterface(NEXTGEN_BUDGET_TAG, tag);
    else if (SUCCEEDED(hr)) hr = E_FAIL;
    tag->Release();
    if (FAILED(hr)) return hr;
    *ready = gpu.Detach();
    return S_OK;
}

extern "C" HRESULT __cdecl nextgen_cache_read_raw(ID3D12Device* device,
    const WCHAR* dll, const WCHAR* file, const void* expected, UINT32 size,
    ID3D12Resource** ready) {
    return cache_read_impl(device, dll, file, expected, size, size, 0, ready);
}
extern "C" HRESULT __cdecl nextgen_cache_read_compressed(ID3D12Device* device,
    const WCHAR* dll, const WCHAR* file, const void* expected, UINT32 size,
    UINT32 stored, ID3D12Resource** ready) {
    if (!stored || stored > size) return E_INVALIDARG;
    return cache_read_impl(device, dll, file, expected, size, stored, 1, ready);
}
