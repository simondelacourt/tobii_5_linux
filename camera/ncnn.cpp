// Thin adapter for ncnn's Vulkan C++ API. One local socket on fd 0.
// A driver failure must not bring down Headway or change the selected GPU.
#include <net.h>
#include <gpu.h>
#include <dlfcn.h>
#include <cstdio>
#include <string>
#include <set>
#include <unistd.h>

static int device(const std::string& wanted) {
    if (ncnn::create_gpu_instance() != 0) return -1;
    auto loader = dlopen("libvulkan.so.1", RTLD_NOW);
    if (!loader) return -1;
    auto proc = (PFN_vkGetInstanceProcAddr)dlsym(loader, "vkGetInstanceProcAddr");
    if (!proc) return -1;
    auto properties = (PFN_vkGetPhysicalDeviceProperties2)proc(
        ncnn::get_gpu_instance(), "vkGetPhysicalDeviceProperties2");
    if (!properties) return -1;
    int match = -1;
    // Flatpak can expose multiple Vulkan drivers for one physical GPU.
    std::set<std::string> seen;
    for (int i = 0; i < ncnn::get_gpu_count(); ++i) {
        const auto& info = ncnn::get_gpu_info(i);
        if (info.type() == 3) continue; // software Vulkan
        VkPhysicalDeviceIDProperties id{};
        id.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ID_PROPERTIES;
        VkPhysicalDeviceProperties2 props{};
        props.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2;
        props.pNext = &id;
        properties(info.physicalDevice(), &props);
        char uuid[33];
        for (int j = 0; j < 16; ++j) snprintf(uuid + 2*j, 3, "%02x", id.deviceUUID[j]);
        if (std::string(uuid) == std::string(32, '0')) continue;
        if (!seen.insert(uuid).second) continue;
        if (wanted == "list")
            printf("%s\t%s · %s\n", uuid, info.type() == 1 ? "Integrated" :
                info.type() == 0 ? "Discrete" : "Virtual", info.device_name());
        if (wanted == uuid) {
            match = i;
        }
    }
    return match;
}

static bool transfer(float* data, size_t count, bool send) {
    char* buf = reinterpret_cast<char*>(data);
    size_t left = count * sizeof(float);
    while (left) {
        auto n = send ? write(0, buf, left) : read(0, buf, left);
        if (n <= 0) return false;
        buf += n;
        left -= n;
    }
    return true;
}

int main(int argc, char** argv) {
    if (argc != 3) return 1;
    std::string wanted(argv[1]);
    bool gpu = wanted != "cpu";
    int index = gpu ? device(wanted) : -1;
    if (wanted == "list") return 0;
    if (gpu && (index < 0 || !ncnn::get_gpu_device(index))) return 2;
    ncnn::Net net;
    if (gpu) net.set_vulkan_device(index);
    net.opt.use_vulkan_compute = gpu;
    net.opt.num_threads = 2;
    net.opt.use_fp16_storage = net.opt.use_fp16_packed = net.opt.use_fp16_arithmetic = false;
    bool mesh = std::string(argv[2]) == "mesh";
    int side = mesh ? 192 : 224;
    int count = mesh ? 1404 : 3;
    if (net.load_param(mesh ? "mesh.ncnn.param" : "when.ncnn.param") ||
        net.load_model(mesh ? "mesh.ncnn.bin" : "when.ncnn.bin") ||
        (gpu && !net.opt.use_vulkan_compute)) return 3;
    ncnn::Mat input(side, side, 3);
    while (transfer(input, side * side * 3, false)) {
        auto ex = net.create_extractor();
        ncnn::Mat result, score;
        if (ex.input("in0", input) || ex.extract("out0", result) ||
            result.w * result.h * result.c != count || result.elemsize != 4) return 4;
        if (mesh && (ex.extract("out1", score) || score.empty())) return 5;
        // A 1x1xC output can have padding between channels.
        result = result.reshape(count);
        if (result.empty() || !transfer(result, count, true) ||
            (mesh && !transfer(score, 1, true))) return 6;
    }
}
