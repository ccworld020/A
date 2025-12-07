/**
 * 文件管理系统 - 前端应用核心模块
 * @description 提供API调用、文件管理、用户认证等核心功能
 * @version 1.0.0
 */

// ========== 配置与常量 ==========
const API_BASE_URL = 'http://192.168.1.196:8080/api/v1';
// const API_BASE_URL = 'http://127.0.0.1:8080/api/v1';

// ========== DOM优化工具 ==========
class DOMOptimizer {
    // 使用DocumentFragment批量创建元素，减少重排重绘
    static createFragmentFromHTML(html) {
        const template = document.createElement('template');
        template.innerHTML = html.trim();
        return template.content;
    }

    // 批量样式修改，减少重排重绘
    static batchStyleUpdate(element, styles) {
        const style = element.style;
        Object.assign(style, styles);
    }

    // 批量类名修改
    static batchClassUpdate(element, classesToAdd = [], classesToRemove = []) {
        const classList = element.classList;
        classesToAdd.forEach(cls => classList.add(cls));
        classesToRemove.forEach(cls => classList.remove(cls));
    }

    // 防抖的样式修改
    static debouncedStyleUpdate(element, styles, delay = 16) {
        if (element._styleUpdateTimeout) {
            clearTimeout(element._styleUpdateTimeout);
        }
        element._styleUpdateTimeout = setTimeout(() => {
            this.batchStyleUpdate(element, styles);
        }, delay);
    }

    // 虚拟滚动优化 - 只渲染可见元素
    static createVirtualScroller(container, items, itemHeight, renderItem) {
        let scrollTop = 0;
        let visibleStart = 0;
        let visibleEnd = 0;

        const updateVisibleRange = () => {
            const containerHeight = container.clientHeight;
            visibleStart = Math.floor(scrollTop / itemHeight);
            visibleEnd = Math.min(
                visibleStart + Math.ceil(containerHeight / itemHeight) + 1,
                items.length
            );
        };

        const render = () => {
            const fragment = document.createDocumentFragment();
            for (let i = visibleStart; i < visibleEnd; i++) {
                const itemElement = renderItem(items[i], i);
                itemElement.style.position = 'absolute';
                itemElement.style.top = (i * itemHeight) + 'px';
                itemElement.style.height = itemHeight + 'px';
                fragment.appendChild(itemElement);
            }
            container.innerHTML = '';
            container.appendChild(fragment);
        };

        container.addEventListener('scroll', () => {
            scrollTop = container.scrollTop;
            updateVisibleRange();
            render();
        });

        updateVisibleRange();
        render();
    }
}

// ========== 全局状态管理 ==========
const AppState = {
    accessToken: localStorage.getItem('accessToken') || '',
    refreshToken: localStorage.getItem('refreshToken') || '',
    currentPage: 1,
    pageSize: 1000, // 设置为最大页面大小，获取更多文件数据
    totalFiles: 0,
    uploadController: null,
    uploadQueue: [],
    isUploading: false,
    currentUserRole: null,
    currentPageFileCount: 0 // 当前页返回的文件数量
};

// 提供向后兼容的getter/setter，避免直接访问全局变量
Object.defineProperties(window, {
    accessToken: {
        get: () => AppState.accessToken,
        set: (value) => AppState.accessToken = value
    },
    refreshToken: {
        get: () => AppState.refreshToken,
        set: (value) => AppState.refreshToken = value
    },
    currentPage: {
        get: () => AppState.currentPage,
        set: (value) => AppState.currentPage = value
    },
    pageSize: {
        get: () => AppState.pageSize,
        set: (value) => AppState.pageSize = value
    },
    totalFiles: {
        get: () => AppState.totalFiles,
        set: (value) => AppState.totalFiles = value
    },
    currentPageFileCount: {
        get: () => AppState.currentPageFileCount,
        set: (value) => AppState.currentPageFileCount = value
    },
    uploadController: {
        get: () => AppState.uploadController,
        set: (value) => AppState.uploadController = value
    },
    uploadQueue: {
        get: () => AppState.uploadQueue,
        set: (value) => AppState.uploadQueue = value
    },
    isUploading: {
        get: () => AppState.isUploading,
        set: (value) => AppState.isUploading = value
    }
});

// ========== 工具函数 ==========

// 统一的模态框工具函数（兼容 Bootstrap 4 和 5）
// 存储模态框实例的缓存
const modalInstances = new Map();

/**
 * 获取模态框实例（兼容 Bootstrap 4 和 5）
 * @param {string|HTMLElement} modalId - 模态框ID或元素
 * @returns {Object} 模态框实例
 */
function getModalInstance(modalId) {
    const modalElement = typeof modalId === 'string' ? document.getElementById(modalId) : modalId;
    if (!modalElement) {
        console.error('模态框元素未找到:', modalId);
        return null;
    }
    
    const elementId = modalElement.id || 'modal-' + Math.random().toString(36).substr(2, 9);
    
    // 尝试 Bootstrap 5 方式
    if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
        try {
            // 先尝试获取现有实例
            let instance = bootstrap.Modal.getInstance(modalElement);
            if (!instance) {
                // 创建新实例
                instance = new bootstrap.Modal(modalElement, {
                    backdrop: true,
                    keyboard: true,
                    focus: true
                });
                // 缓存实例
                modalInstances.set(elementId, instance);
            }
            return instance;
        } catch (e) {
            console.warn('Bootstrap 5 Modal 初始化失败，尝试其他方式:', e);
        }
    }
    
    // 尝试 Bootstrap 4 jQuery 方式
    if (typeof $ !== 'undefined' && $.fn.modal) {
        // 检查是否已有缓存的实例
        if (modalInstances.has(elementId)) {
            return modalInstances.get(elementId);
        }
        
        const instance = {
            show: () => {
                $(modalElement).modal('show');
            },
            hide: () => {
                $(modalElement).modal('hide');
                // 清理可能残留的 backdrop
                setTimeout(() => {
                    $('body').removeClass('modal-open');
                    $('.modal-backdrop').remove();
                }, 300);
            },
            toggle: () => {
                $(modalElement).modal('toggle');
            },
            dispose: () => {
                $(modalElement).modal('dispose');
                modalInstances.delete(elementId);
            },
            _element: modalElement
        };
        
        // 缓存实例
        modalInstances.set(elementId, instance);
        return instance;
    }
    
    console.error('未找到 Bootstrap Modal 支持');
    return null;
}

// 全局初始化：确保所有模态框的关闭按钮都能正常工作
document.addEventListener('DOMContentLoaded', function() {
    // 已绑定事件的按钮标记
    const boundCloseButtons = new WeakSet();
    
    // 确保所有关闭按钮都能正常工作（兼容 Bootstrap 4 和 5）
    function initModalCloseButtons() {
        // 为所有关闭按钮添加点击事件（防止重复绑定）
        const closeSelectors = '[data-bs-dismiss="modal"], [data-dismiss="modal"], .btn-close, .btn-close-custom, .btn-close-white';
        document.querySelectorAll(closeSelectors).forEach(btn => {
            // 如果已经绑定过，跳过
            if (boundCloseButtons.has(btn)) return;
            
            // 标记为已绑定
            boundCloseButtons.add(btn);
            
            btn.addEventListener('click', function(e) {
                e.preventDefault();
                e.stopPropagation();
                // 找到最近的模态框
                const modal = this.closest('.modal');
                if (modal) {
                    console.log('关闭弹窗:', modal.id || '未命名');
                    hideModal(modal);
                }
            });
        });
    }
    
    // 为模态框中的取消按钮也添加关闭功能
    function initModalCancelButtons() {
        const cancelSelectors = '.modal-footer .btn-secondary, .modal-footer .btn[data-bs-dismiss="modal"], .modal-footer .btn[data-dismiss="modal"]';
        document.querySelectorAll(cancelSelectors).forEach(btn => {
            // 如果已经绑定过，跳过
            if (boundCloseButtons.has(btn)) return;
            
            // 标记为已绑定
            boundCloseButtons.add(btn);
            
            btn.addEventListener('click', function(e) {
                // 找到最近的模态框
                const modal = this.closest('.modal');
                if (modal) {
                    console.log('取消按钮关闭弹窗:', modal.id || '未命名');
                    hideModal(modal);
                }
            });
        });
    }
    
    // 初始化关闭按钮
    initModalCloseButtons();
    initModalCancelButtons();
    
    // 监听动态添加的模态框
    const observer = new MutationObserver(function(mutations) {
        mutations.forEach(function(mutation) {
            mutation.addedNodes.forEach(function(node) {
                if (node.nodeType === 1) { // Element node
                    if (node.classList && node.classList.contains('modal')) {
                        initModalCloseButtons();
                        initModalCancelButtons();
                    }
                    // 检查子元素中的关闭按钮
                    if (node.querySelectorAll) {
                        const closeSelectors = '[data-bs-dismiss="modal"], [data-dismiss="modal"], .btn-close, .btn-close-custom, .btn-close-white';
                        const closeButtons = node.querySelectorAll(closeSelectors);
                        closeButtons.forEach(btn => {
                            // 如果已经绑定过，跳过
                            if (boundCloseButtons.has(btn)) return;
                            
                            // 标记为已绑定
                            boundCloseButtons.add(btn);
                            
                            btn.addEventListener('click', function(e) {
                                e.preventDefault();
                                e.stopPropagation();
                                const modal = this.closest('.modal');
                                if (modal) {
                                    hideModal(modal);
                                }
                            });
                        });
                    }
                }
            });
        });
    });
    
    observer.observe(document.body, {
        childList: true,
        subtree: true
    });
    
    // 点击模态框背景关闭模态框（仅在点击背景时，不点击内容）
    document.addEventListener('click', function(e) {
        // 检查是否点击了模态框背景（不是模态框内容）
        if (e.target.classList.contains('modal') && 
            (e.target.classList.contains('show') || e.target.classList.contains('in'))) {
            // 检查是否允许点击背景关闭
            const backdrop = e.target.getAttribute('data-bs-backdrop') || e.target.getAttribute('data-backdrop');
            if (backdrop !== 'static') {
                hideModal(e.target);
            }
        }
    });
    
    // 确保 ESC 键可以关闭模态框
    document.addEventListener('keydown', function(e) {
        if (e.key === 'Escape') {
            // 先检查是否有打开的模态框
            const openModal = document.querySelector('.modal.show, .modal.in');
            if (openModal) {
                const backdrop = openModal.getAttribute('data-bs-backdrop') || openModal.getAttribute('data-backdrop');
                if (backdrop !== 'static') {
                    hideModal(openModal);
                }
            } else {
                // 如果没有打开的模态框，检查是否有打开的下拉菜单
                const openDropdown = document.querySelector('.dropdown-menu.show, .dropdown-menu.in');
                if (openDropdown) {
                    const dropdownToggle = document.querySelector('[data-bs-toggle="dropdown"].show, [data-toggle="dropdown"].show');
                    if (dropdownToggle) {
                        if (typeof $ !== 'undefined' && $.fn.dropdown) {
                            $(dropdownToggle).dropdown('hide');
                        } else if (typeof bootstrap !== 'undefined' && bootstrap.Dropdown) {
                            const dropdownInstance = bootstrap.Dropdown.getInstance(dropdownToggle);
                            if (dropdownInstance) {
                                dropdownInstance.hide();
                            }
                        }
                    }
                }
            }
        }
    });
    
    // 用户下拉菜单：点击外部关闭
    document.addEventListener('click', function(e) {
        // 检查是否点击了下拉菜单外部
        const dropdownToggle = document.querySelector('[data-bs-toggle="dropdown"], [data-toggle="dropdown"]');
        const dropdownMenu = document.querySelector('.dropdown-menu.show, .dropdown-menu.in');
        
        if (dropdownMenu && dropdownToggle) {
            // 如果点击的不是下拉菜单或其触发器
            if (!dropdownMenu.contains(e.target) && !dropdownToggle.contains(e.target)) {
                if (typeof $ !== 'undefined' && $.fn.dropdown) {
                    $(dropdownToggle).dropdown('hide');
                } else if (typeof bootstrap !== 'undefined' && bootstrap.Dropdown) {
                    const dropdownInstance = bootstrap.Dropdown.getInstance(dropdownToggle);
                    if (dropdownInstance) {
                        dropdownInstance.hide();
                    }
                }
            }
        }
    });
    
    // 全局初始化导航栏折叠功能（兼容 Bootstrap 4 和 5）
    if (typeof $ !== 'undefined' && $.fn.collapse) {
        // Bootstrap 4 jQuery 方式
        $('.navbar-toggler').on('click', function(e) {
            e.preventDefault();
            var target = $(this).data('target') || $(this).attr('data-target');
            if (!target) {
                target = $(this).data('bs-target') || $(this).attr('data-bs-target');
            }
            if (target) {
                $(target).collapse('toggle');
            }
        });
        
        // 点击导航链接后自动关闭折叠菜单（移动端）
        $('.navbar-nav .nav-link').on('click', function() {
            if (window.innerWidth < 992) {
                $('.navbar-collapse').collapse('hide');
            }
        });
        
        // 点击外部区域关闭导航栏
        $(document).on('click', function(e) {
            if (!$(e.target).closest('.navbar').length) {
                $('.navbar-collapse').collapse('hide');
            }
        });
        
        console.log('Navbar collapse initialized globally');
    } else if (typeof bootstrap !== 'undefined') {
        // Bootstrap 5 原生方式
        document.querySelectorAll('.navbar-toggler').forEach(toggler => {
            toggler.addEventListener('click', function() {
                const target = this.getAttribute('data-bs-target') || this.getAttribute('data-target');
                if (target) {
                    const collapseElement = document.querySelector(target);
                    if (collapseElement) {
                        const collapse = new bootstrap.Collapse(collapseElement, {
                            toggle: true
                        });
                    }
                }
            });
        });
        console.log('Navbar collapse initialized with Bootstrap 5');
    }
    
    // 智能定位下拉菜单，防止超出屏幕
    function adjustDropdownPosition() {
        // 移动端小屏幕时，下拉菜单已经通过CSS设置为静态定位，不需要调整
        if (window.innerWidth <= 575.98) {
            return;
        }
        
        document.querySelectorAll('.dropdown-menu.show, .dropdown-menu.in').forEach(menu => {
            const rect = menu.getBoundingClientRect();
            const viewportWidth = window.innerWidth;
            const viewportHeight = window.innerHeight;
            const padding = 10; // 距离边缘的最小距离
            
            // 检查是否超出右边界
            if (rect.right > viewportWidth - padding) {
                const overflow = rect.right - (viewportWidth - padding);
                // 如果超出很多，切换到左侧对齐
                if (overflow > rect.width * 0.3) {
                    menu.classList.add('force-left');
                    DOMOptimizer.batchStyleUpdate(menu, {
                        right: 'auto',
                        left: '0',
                        transform: 'none'
                    });
                } else {
                    // 只超出一点，调整right值
                    const currentRight = parseInt(window.getComputedStyle(menu).right) || 0;
                    DOMOptimizer.batchStyleUpdate(menu, {
                        right: (currentRight + overflow) + 'px'
                    });
                }
            }
            
            // 检查是否超出左边界
            if (rect.left < padding) {
                const overflow = padding - rect.left;
                DOMOptimizer.batchStyleUpdate(menu, {
                    left: padding + 'px',
                    right: 'auto',
                    transform: 'none'
                });
            }
            
            // 检查是否超出下边界
            if (rect.bottom > viewportHeight - padding) {
                const availableHeight = viewportHeight - rect.top - padding;
                if (availableHeight > 100) {
                    DOMOptimizer.batchStyleUpdate(menu, {
                        maxHeight: availableHeight + 'px',
                        overflowY: 'auto'
                    });
                } else {
                    // 空间太小，改为向上展开
                    DOMOptimizer.batchStyleUpdate(menu, {
                        top: 'auto',
                        bottom: '100%',
                        marginTop: '0',
                        marginBottom: '0.5rem'
                    });
                }
            }
            
            // 检查是否超出上边界
            if (rect.top < padding) {
                DOMOptimizer.batchStyleUpdate(menu, {
                    top: padding + 'px',
                    marginTop: '0'
                });
            }
        });
    }
    
    // 监听下拉菜单显示事件
    if (typeof $ !== 'undefined') {
        // Bootstrap 4
        $(document).on('show.bs.dropdown', function() {
            setTimeout(adjustDropdownPosition, 10);
        });
        $(document).on('shown.bs.dropdown', function() {
            adjustDropdownPosition();
        });
    } else if (typeof bootstrap !== 'undefined') {
        // Bootstrap 5
        document.querySelectorAll('[data-bs-toggle="dropdown"], [data-toggle="dropdown"]').forEach(toggle => {
            toggle.addEventListener('show.bs.dropdown', function() {
                setTimeout(adjustDropdownPosition, 10);
            });
            toggle.addEventListener('shown.bs.dropdown', function() {
                adjustDropdownPosition();
            });
        });
    }
    
    // 窗口大小改变时重新调整
    let resizeTimer;
    window.addEventListener('resize', function() {
        clearTimeout(resizeTimer);
        resizeTimer = setTimeout(adjustDropdownPosition, 100);
    });
    
    console.log('Dropdown position adjustment initialized');

    // Index页面相关初始化（合并自index.js）
    // 延迟执行初始化，等待DOM完全加载
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function() {
            console.log('DOM 加载完成，开始初始化页面...');
            initializeIndexPage();
        });
    } else {
        // DOM已经加载完成
        console.log('DOM 已经加载完成，开始初始化页面...');
        initializeIndexPage();
    }

    function initializeIndexPage() {
        // 多次检查 Masonry 库加载状态
        console.log('开始检查 Masonry 库加载状态...');

        function checkMasonryLoaded() {
            if (typeof window.Masonry !== 'undefined') {
                console.log('✅ Masonry 库已成功加载，版本:', window.Masonry.prototype.version || 'unknown');
                return true;
            }

            // 检查全局 Masonry
            if (typeof Masonry !== 'undefined') {
                console.log('✅ Masonry 库已成功加载 (全局变量)，版本:', Masonry.prototype.version || 'unknown');
                window.Masonry = Masonry; // 确保 window.Masonry 存在
                return true;
            }

            console.warn('❌ Masonry 库未加载');
            console.log('检查脚本标签:');
            const scripts = document.querySelectorAll('script[src*="masonry"]');
            scripts.forEach(script => console.log('发现脚本:', script.src));

            // 尝试手动加载 Masonry
            console.log('尝试手动初始化 Masonry...');
            if (typeof window.Masonry === 'undefined' && typeof Masonry === 'undefined') {
                // 如果 Masonry 脚本存在但未加载，尝试动态加载
                const masonryScript = document.querySelector('script[src*="masonry.pkgd.min.js"]');
                if (masonryScript) {
                    console.log('Masonry 脚本存在但未执行，尝试重新加载...');
                    // 强制重新执行脚本
                    try {
                        eval(masonryScript.textContent || '');
                        console.log('手动执行 Masonry 脚本成功');
                    } catch (e) {
                        console.error('手动执行 Masonry 脚本失败:', e);
                    }
                }
            }

            return false;
        }

        // 立即检查一次
        const masonryLoaded = checkMasonryLoaded();

        // 如果未加载，延迟检查
        if (!masonryLoaded) {
            setTimeout(() => {
                console.log('延迟检查 Masonry 库...');
                checkMasonryLoaded();
            }, 500);
        }

        // 延迟执行初始化，确保 DOM 元素都已准备好
        setTimeout(() => {
            console.log('开始初始化 Index 页面...');

            // 再次检查关键 DOM 元素
            const categoryFilter = document.getElementById('categoryFilter');
            const albumFilter = document.getElementById('albumFilter');
            const subjectFilter = document.getElementById('subjectFilter');

            console.log('DOM 元素检查结果:');
            console.log('- categoryFilter:', categoryFilter ? '✅ 存在' : '❌ 不存在');
            console.log('- albumFilter:', albumFilter ? '✅ 存在' : '❌ 不存在');
            console.log('- subjectFilter:', subjectFilter ? '✅ 存在' : '❌ 不存在');

            if (!categoryFilter || !albumFilter || !subjectFilter) {
                console.error('❌ 关键筛选器元素不存在，跳过初始化');
                return;
            }

            try {
                initIndexPage();
                // 初始化布局按钮状态
                onLayoutChange(indexCurrentFilters.layout);
                console.log('✅ Index 页面初始化完成');
            } catch (error) {
                console.error('❌ Index 页面初始化失败:', error);
            }
        }, 200);
    }

    // 设置布局控制按钮事件监听器
    const controls = document.querySelector('.controls');
    if (controls) {
        controls.addEventListener('click', function(e) {
            const btn = e.target.closest('.control-btn');
            if (!btn || btn.classList.contains('active')) return;

            // 移除所有 active 类
            document.querySelectorAll('.control-btn').forEach(b => b.classList.remove('active'));
            btn.classList.add('active');

            const mode = btn.dataset.mode;
            onLayoutChange(mode);
        });
    }

    // 添加窗口大小变化监听器
    window.addEventListener('resize', debounce(handleResize, 250));

    // 初始化文件预览模态框实例（单例模式）
    const modalElement = document.getElementById('filePreviewModal');
    if (modalElement && typeof bootstrap !== 'undefined' && bootstrap.Modal) {
        indexFilePreviewModalInstance = new bootstrap.Modal(modalElement, {
            backdrop: true,
            keyboard: true,
            focus: true
        });

        // 手动为关闭按钮添加事件监听器，确保能正确关闭
        const closeButton = modalElement.querySelector('.btn-close-custom');
        if (closeButton) {
            closeButton.addEventListener('click', function(e) {
                e.preventDefault();
                e.stopPropagation();
                if (indexFilePreviewModalInstance) {
                    indexFilePreviewModalInstance.hide();
                }
            });
        }

        // 为模态框背景点击添加关闭功能
        modalElement.addEventListener('click', function(e) {
            if (e.target === modalElement) {
                if (indexFilePreviewModalInstance) {
                    indexFilePreviewModalInstance.hide();
                }
            }
        });

        // 监听 ESC 键关闭
        document.addEventListener('keydown', function(e) {
            if (e.key === 'Escape' && modalElement.classList.contains('show')) {
                if (indexFilePreviewModalInstance) {
                    indexFilePreviewModalInstance.hide();
                }
            }
        });

        console.log('文件预览模态框初始化完成');
    }

    console.log('页面初始化完成');
});

/**
 * 显示模态框
 * @param {string|HTMLElement} modalId - 模态框ID或元素
 */
function showModal(modalId) {
    try {
        const modal = getModalInstance(modalId);
        if (modal && typeof modal.show === 'function') {
            modal.show();
        } else {
            console.error('无法显示模态框，实例无效:', modalId);
            // 备用方案：直接使用 jQuery 或 Bootstrap 原生方法
            const modalElement = typeof modalId === 'string' ? document.getElementById(modalId) : modalId;
            if (modalElement) {
                if (typeof $ !== 'undefined' && $.fn.modal) {
                    $(modalElement).modal('show');
                } else if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
                    const instance = new bootstrap.Modal(modalElement);
                    instance.show();
                }
            }
        }
    } catch (error) {
        console.error('显示模态框时出错:', error, modalId);
        // 备用方案
        const modalElement = typeof modalId === 'string' ? document.getElementById(modalId) : modalId;
        if (modalElement) {
            if (typeof $ !== 'undefined' && $.fn.modal) {
                $(modalElement).modal('show');
            } else if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
                const instance = new bootstrap.Modal(modalElement);
                instance.show();
            }
        }
    }
}

/**
 * 隐藏模态框
 * @param {string|HTMLElement} modalId - 模态框ID或元素
 */
function hideModal(modalId) {
    const modalElement = typeof modalId === 'string' ? document.getElementById(modalId) : modalId;
    if (!modalElement) {
        console.error('模态框元素未找到:', modalId);
        return;
    }
    
    // 强制关闭函数
    const forceClose = () => {
        modalElement.classList.remove('show', 'in');
        modalElement.style.display = 'none';
        modalElement.setAttribute('aria-hidden', 'true');
        modalElement.removeAttribute('aria-modal');
        // 移除所有 backdrop
        document.querySelectorAll('.modal-backdrop').forEach(backdrop => backdrop.remove());
        document.body.classList.remove('modal-open');
        document.body.style.overflow = '';
        document.body.style.paddingRight = '';
    };
    
    try {
        // 优先使用 jQuery (Bootstrap 4)
        if (typeof $ !== 'undefined' && $.fn.modal) {
            $(modalElement).modal('hide');
            setTimeout(() => {
                $('body').removeClass('modal-open');
                $('.modal-backdrop').remove();
                $(modalElement).removeClass('show in').css('display', 'none');
            }, 300);
            // 双重保障
            setTimeout(forceClose, 600);
            return;
        }
        
        // 使用 Bootstrap 5
        if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
            const instance = bootstrap.Modal.getInstance(modalElement);
            if (instance) {
                instance.hide();
            }
            setTimeout(() => {
                if (modalElement.classList.contains('show')) {
                    forceClose();
                }
            }, 500);
            return;
        }
        
        // 使用缓存的实例
        const modal = getModalInstance(modalId);
        if (modal && typeof modal.hide === 'function') {
            modal.hide();
            setTimeout(() => {
                if (modalElement.classList.contains('show') || modalElement.classList.contains('in')) {
                    forceClose();
                }
            }, 500);
            return;
        }
        
        // 直接强制关闭
        forceClose();
    } catch (error) {
        console.error('隐藏模态框时出错:', error, modalId);
        forceClose();
    }
}

// 显示指定区域（多页面应用中改为页面跳转）
/**
 * 页面导航函数 - 跳转到指定页面
 * @param {string} sectionName - 页面名称
 */
function showSection(sectionName) {
    const pageMap = {
        'files': 'files.html',
        'upload': 'upload.html',
        'categories': 'categories.html',
        'tags': 'tags.html',
        'profile': 'profile.html'
    };
    
    const targetPage = pageMap[sectionName];
    if (targetPage) {
        window.location.href = targetPage;
    }
}

// ========== 认证相关 ==========

// 用户注册
async function register() {
    const username = document.getElementById('regUsername').value;
    const password = document.getElementById('regPassword').value;
    const email = document.getElementById('regEmail').value || null;
    const phone = document.getElementById('regPhone').value || null;
    const nickName = document.getElementById('regNickName').value || null;

    try {
        const response = await fetch(`${API_BASE_URL}/auth/register`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json'
            },
            body: JSON.stringify({
                username,
                password,
                email,
                phone,
                nick_name: nickName
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('注册成功！请登录', 'success');
            // 切换到登录标签
            document.getElementById('login-tab').click();
            // 清空注册表单
            document.getElementById('registerForm').reset();
        } else {
            showAlert(data.msg || '注册失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 用户登录
async function login() {
    const usernameOrEmail = document.getElementById('loginUsername').value;
    const password = document.getElementById('loginPassword').value;

    try {
        const response = await fetch(`${API_BASE_URL}/auth/login`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json'
            },
            body: JSON.stringify({
                username_or_email: usernameOrEmail,
                password
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            accessToken = data.data.access_token;
            refreshToken = data.data.refresh_token;
            localStorage.setItem('accessToken', accessToken);
            localStorage.setItem('refreshToken', refreshToken);

            showAlert('登录成功！', 'success');
            // 跳转到文件管理页面
            setTimeout(() => {
                window.location.href = 'files.html';
            }, 500);
        } else {
            showAlert(data.msg || '登录失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 退出登录
function logout() {
    accessToken = '';
    refreshToken = '';
    localStorage.removeItem('accessToken');
    localStorage.removeItem('refreshToken');
    // 跳转到登录页面
    window.location.href = 'login.html';
}

// 刷新 Token
async function refreshAccessToken() {
    if (!refreshToken) {
        logout();
        return false;
    }

    try {
        const response = await fetch(`${API_BASE_URL}/auth/refresh`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json'
            },
            body: JSON.stringify({
                refresh_token: refreshToken
            })
        });

        let data;
        try {
            data = await response.json();
        } catch (e) {
            console.error('刷新token响应解析失败:', e);
            showAlert('登录已过期，请重新登录', 'warning');
            logout();
            return false;
        }

        if (response.ok && data.code === 0) {
            accessToken = data.data.access_token;
            refreshToken = data.data.refresh_token;
            localStorage.setItem('accessToken', accessToken);
            localStorage.setItem('refreshToken', refreshToken);
            return true;
        } else {
            // 刷新token失败，可能是用户状态变更或token无效
            const errorMsg = data.msg || '登录已过期';
            if (errorMsg.includes('inactive') || errorMsg.includes('not found')) {
                showAlert('账户状态异常，请重新登录', 'warning');
            } else {
                showAlert('登录已过期，请重新登录', 'warning');
            }
            logout();
            return false;
        }
    } catch (error) {
        console.error('刷新token失败:', error);
        showAlert('网络错误，请检查网络连接后重新登录', 'warning');
        logout();
        return false;
    }
}

// 带认证的 API 请求
async function apiRequest(url, options = {}) {
    const headers = {
        'Content-Type': 'application/json',
        ...options.headers
    };

    if (accessToken) {
        headers['Authorization'] = `Bearer ${accessToken}`;
    }

    let response = await fetch(url, {
        ...options,
        headers
    });

    // 如果 token 过期，尝试刷新
    if (response.status === 401) {
        const refreshed = await refreshAccessToken();
        if (refreshed) {
            // 更新headers中的token
            headers['Authorization'] = `Bearer ${accessToken}`;
            // 重新发送请求
            response = await fetch(url, {
                ...options,
                headers
            });
            
            // 如果刷新后仍然401，说明用户状态有问题，需要重新登录
            if (response.status === 401) {
                showAlert('登录已过期，请重新登录', 'warning');
                logout();
                // 返回响应，让调用者知道请求失败
                return response;
            }
        } else {
            // 刷新失败，已经logout了，直接返回响应
            return response;
        }
    }

    return response;
}

// ========== 用户信息相关 ==========

// 全局变量：用户角色（向后兼容）
let currentUserRole = AppState.currentUserRole;

// 加载用户信息
async function loadUserInfo() {
    try {
        const response = await apiRequest(`${API_BASE_URL}/users/me`);
        const data = await response.json();

        if (response.ok && data.code === 0) {
            const user = data.data;
            currentUserRole = user.role; // 保存用户角色
            
            // 安全地设置元素值，检查元素是否存在
            const usernameDisplay = document.getElementById('usernameDisplay');
            if (usernameDisplay) {
                usernameDisplay.textContent = user.nick_name || user.username;
            }
            
            // 更新用户头像显示
            const userAvatarImg = document.getElementById('userAvatarImg');
            const userAvatarIcon = document.getElementById('userAvatarIcon');
            const userAvatarWrapper = userAvatarImg ? userAvatarImg.closest('.user-avatar-wrapper') : null;
            
            if (userAvatarImg && userAvatarIcon && user.avatar) {
                // 如果有头像URL，显示头像图片
                userAvatarImg.src = user.avatar;
                userAvatarImg.onload = function() {
                    userAvatarImg.style.display = 'block';
                    userAvatarIcon.style.display = 'none';
                    if (userAvatarWrapper) {
                        userAvatarWrapper.classList.remove('loading');
                    }
                };
                userAvatarImg.onerror = function() {
                    // 如果头像加载失败，显示默认图标
                    userAvatarImg.style.display = 'none';
                    userAvatarIcon.style.display = 'block';
                    if (userAvatarWrapper) {
                        userAvatarWrapper.classList.remove('loading');
                    }
                };
                // 添加加载状态
                if (userAvatarWrapper) {
                    userAvatarWrapper.classList.add('loading');
                }
            } else if (userAvatarIcon) {
                // 如果没有头像，显示默认图标
                if (userAvatarImg) {
                    userAvatarImg.style.display = 'none';
                }
                userAvatarIcon.style.display = 'block';
                if (userAvatarWrapper) {
                    userAvatarWrapper.classList.remove('loading');
                }
            }
            
            const profileUsername = document.getElementById('profileUsername');
            if (profileUsername) {
                profileUsername.value = user.username;
            }
            
            const profileEmail = document.getElementById('profileEmail');
            if (profileEmail) {
                profileEmail.value = user.email || '';
            }
            
            const profilePhone = document.getElementById('profilePhone');
            if (profilePhone) {
                profilePhone.value = user.phone || '';
            }
            
            const profileNickName = document.getElementById('profileNickName');
            if (profileNickName) {
                profileNickName.value = user.nick_name || '';
            }
            
            const profileAvatar = document.getElementById('profileAvatar');
            if (profileAvatar) {
                profileAvatar.value = user.avatar || '';
            }
            
            // 根据用户角色显示/隐藏最终回收站按钮
            updateRecycleBinVisibility();
        }
    } catch (error) {
        console.error('加载用户信息失败：', error);
    }
}

// 根据用户角色更新回收站按钮的显示
function updateRecycleBinVisibility() {
    // 更新用户下拉菜单中的最终回收站选项
    const finalRecycleBinMenuItem = document.getElementById('finalRecycleBinMenuItem');
    if (finalRecycleBinMenuItem) {
        // 只有admin用户才能看到最终回收站
        if (currentUserRole === 'admin') {
            finalRecycleBinMenuItem.style.display = 'block';
        } else {
            finalRecycleBinMenuItem.style.display = 'none';
        }
    }
}

// 更新个人信息
async function updateProfile() {
    const nickName = document.getElementById('profileNickName').value || null;
    const avatar = document.getElementById('profileAvatar').value || null;

    try {
        const response = await apiRequest(`${API_BASE_URL}/users/me`, {
            method: 'PATCH',
            body: JSON.stringify({
                nick_name: nickName,
                avatar
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('个人信息更新成功！', 'success');
            loadUserInfo();
        } else {
            showAlert(data.msg || '更新失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 修改密码
async function changePassword() {
    const oldPassword = document.getElementById('oldPassword').value;
    const newPassword = document.getElementById('newPassword').value;

    try {
        const response = await apiRequest(`${API_BASE_URL}/users/me/password`, {
            method: 'PATCH',
            body: JSON.stringify({
                old_password: oldPassword,
                new_password: newPassword
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('密码修改成功！', 'success');
            document.getElementById('changePasswordForm').reset();
        } else {
            showAlert(data.msg || '密码修改失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// ========== 文件管理相关 ==========

// 加载文件列表
async function loadFiles(page = 1) {
    console.log('loadFiles called with page:', page, 'current pageSize:', pageSize); // 调试信息
    currentPage = page;

    // 确保分页容器存在
    const paginationContainer = document.getElementById('filesPagination');
    if (!paginationContainer) {
        console.error('Pagination container not found!');
    }

    const search = document.getElementById('fileSearch')?.value || '';
    const categoryId = document.getElementById('categoryFilter')?.value || '';
    const tagId = document.getElementById('tagFilter')?.value || '';

    console.log('Search filters:', { search, categoryId, tagId }); // 调试信息

    const params = new URLSearchParams({
        page: page.toString(),
        page_size: pageSize.toString()
    });

    if (search) params.append('search', search);
    if (categoryId) params.append('category_id', categoryId);
    if (tagId) params.append('tag_id', tagId);

    try {
        const response = await apiRequest(`${API_BASE_URL}/files?${params}`);
        let data;
        try {
            data = await response.json();
        } catch (e) {
            showAlert('服务器响应格式错误，无法加载文件列表', 'danger');
            return;
        }

        if (response.ok && data.code === 0) {
            console.log('API Response Data:', data.data); // 调试信息
            console.log('Files count:', data.data.files ? data.data.files.length : 0);
            console.log('Total files:', data.data.total);
            console.log('Current page:', data.data.page);
            console.log('Page size:', data.data.page_size);

            // 计算期望的总页数
            const expectedTotalPages = Math.ceil((data.data.total || 0) / pageSize);
            console.log('Expected total pages based on frontend pageSize:', expectedTotalPages);
            console.log('Backend returned total pages:', Math.ceil((data.data.total || 0) / (data.data.page_size || 20)));

            displayFiles(data.data.files || []);
            totalFiles = data.data.total || 0;
            currentPageFileCount = data.data.files ? data.data.files.length : 0;
            updatePagination(data.data.page, pageSize, totalFiles); // 使用前端的pageSize而不是后端返回的

            // 智能预加载下一页数据
            const totalPages = Math.ceil(totalFiles / pageSize);
            preloadManager.smartPreload(page, totalPages);
        } else {
            showAlert(data.msg || '加载文件列表失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 显示文件列表 - 卡片式布局版本
function displayFiles(files) {
    const cardContainer = document.getElementById('filesCardBody');

    if (!cardContainer) {
        console.error('filesCardBody not found');
        return;
    }

    // 清空现有内容 - 优化：使用innerHTML = '' 而不是removeChild循环
    cardContainer.innerHTML = '';

    if (!files || files.length === 0) {
        // 使用DocumentFragment优化空状态创建
        const fragment = DOMOptimizer.createFragmentFromHTML(`
            <div class="empty-state w-100">
                <i class="bi bi-folder-x"></i>
                <p>暂无文件</p>
                <small>上传一些文件开始使用吧</small>
            </div>
        `);
        cardContainer.appendChild(fragment);
        return;
    }

    // 使用DocumentFragment批量创建元素，减少重排重绘
    const fragment = document.createDocumentFragment();

    // 批量创建文件卡片
    files.forEach((file, index) => {
        // 验证必要字段
        if (!file || !file.id) {
            console.warn('Invalid file object:', file);
            return;
        }
        
        // 准备数据 - 确保所有值都有默认值
        const fileName = file.name || '未知文件';
        const fileSize = file.size || 0;
        const fileMimeType = file.mime_type || '未知';
        const fileCreatedAt = file.created_at || new Date().toISOString();
        const fileExtension = file.extension || '';
        
        const size = formatFileSize(fileSize);
        const date = new Date(fileCreatedAt).toLocaleString('zh-CN');
        const icon = getFileIcon(fileExtension);
        const isMedia = isImageFile({extension: fileExtension, mime_type: fileMimeType}) || 
                       isVideoFile({extension: fileExtension, mime_type: fileMimeType});
        const isFavorite = file.is_favorite === true || file.is_favorite === 1 || 
                          file.favorite === true || file.favorite === 1;
        
        // 创建卡片容器
        const card = document.createElement('div');
        card.className = 'file-card';
        card.style.animationDelay = `${index * 0.05}s`;
        
        // 卡片头部 - 图标和文件名
        const cardHeader = document.createElement('div');
        cardHeader.className = 'file-card-header';
        
        const iconWrapper = document.createElement('div');
        iconWrapper.className = 'file-card-icon-wrapper';
        
        // 如果是图片/视频且有缩略图，显示缩略图；否则显示图标
        const thumbnailUuid = file.thumbnail_uuid;
        if (isMedia && thumbnailUuid) {
            // 显示缩略图（使用fetch获取，因为需要认证）
            const thumbnailImg = document.createElement('img');
            thumbnailImg.className = 'file-card-thumbnail';
            thumbnailImg.alt = fileName;
            
            // 使用fetch获取缩略图并转换为blob URL
            (async function() {
                try {
                    const response = await apiRequest(`${API_BASE_URL}/files/${file.id}/thumbnail`);
                    if (response.ok) {
                        const blob = await response.blob();
                        thumbnailImg.src = URL.createObjectURL(blob);
                    } else {
                        // 如果加载失败，显示默认图标
                        thumbnailImg.style.display = 'none';
                        const iconElement = document.createElement('i');
                        iconElement.className = `bi ${icon} file-card-icon`;
                        iconWrapper.appendChild(iconElement);
                    }
                } catch (error) {
                    // 如果加载失败，显示默认图标
                    thumbnailImg.style.display = 'none';
                    const iconElement = document.createElement('i');
                    iconElement.className = `bi ${icon} file-card-icon`;
                    iconWrapper.appendChild(iconElement);
                }
            })();
            
            thumbnailImg.onerror = function() {
                // 如果缩略图加载失败，显示默认图标
                this.style.display = 'none';
                const iconElement = document.createElement('i');
                iconElement.className = `bi ${icon} file-card-icon`;
                iconWrapper.appendChild(iconElement);
            };
            iconWrapper.appendChild(thumbnailImg);
        } else {
            // 显示默认图标
            const iconElement = document.createElement('i');
            iconElement.className = `bi ${icon} file-card-icon`;
            iconWrapper.appendChild(iconElement);
        }
        
        const fileNameWrapper = document.createElement('div');
        fileNameWrapper.className = 'file-card-name-wrapper';
        const fileNameElement = document.createElement('h6');
        fileNameElement.className = 'file-card-name';
        fileNameElement.textContent = fileName;
        fileNameElement.title = fileName;
        fileNameWrapper.appendChild(fileNameElement);
        
        // 收藏标识
        if (isFavorite) {
            const favoriteBadge = document.createElement('span');
            favoriteBadge.className = 'file-card-favorite-badge';
            favoriteBadge.innerHTML = '<i class="bi bi-star-fill"></i>';
            favoriteBadge.title = '已收藏';
            fileNameWrapper.appendChild(favoriteBadge);
        }
        
        cardHeader.appendChild(iconWrapper);
        cardHeader.appendChild(fileNameWrapper);
        
        // 卡片主体 - 文件信息
        const cardBody = document.createElement('div');
        cardBody.className = 'file-card-body';
        
        // 文件大小
        const sizeInfo = document.createElement('div');
        sizeInfo.className = 'file-card-info-item';
        sizeInfo.innerHTML = `
            <i class="bi bi-hdd"></i>
            <span>${size}</span>
        `;
        
        // 文件类型
        const typeInfo = document.createElement('div');
        typeInfo.className = 'file-card-info-item';
        typeInfo.innerHTML = `
            <i class="bi bi-filetype-${fileExtension || 'txt'}"></i>
            <span>${fileMimeType || '未知'}</span>
        `;
        
        // 图片/视频尺寸（如果有）
        if (isMedia && file.width && file.height) {
            const dimensionInfo = document.createElement('div');
            dimensionInfo.className = 'file-card-info-item';
            dimensionInfo.innerHTML = `
                <i class="bi bi-arrows-fullscreen"></i>
                <span>${file.width} × ${file.height}</span>
            `;
            cardBody.appendChild(dimensionInfo);
        }
        
        // HLS 图标（仅视频文件）
        if (isVideoFile({extension: fileExtension, mime_type: fileMimeType})) {
            const hlsInfo = document.createElement('div');
            hlsInfo.className = 'file-card-info-item';
            hlsInfo.style.cursor = 'pointer';
            const hasHls = file.hls_path && file.hls_path.trim() !== '';
            hlsInfo.innerHTML = `
                <i class="bi bi-play-circle${hasHls ? '-fill' : ''}" style="color: ${hasHls ? '#28a745' : '#dc3545'};"></i>
                <span style="color: ${hasHls ? '#28a745' : '#dc3545'};">HLS</span>
            `;
            hlsInfo.title = hasHls ? '点击播放 HLS 流' : '点击生成 HLS 流';
            hlsInfo.onclick = function(e) {
                e.stopPropagation();
                if (hasHls) {
                    playHLS(file.id);
                } else {
                    generateHLS(file.id);
                }
            };
            cardBody.appendChild(hlsInfo);
        }
        
        // 上传时间
        const dateInfo = document.createElement('div');
        dateInfo.className = 'file-card-info-item';
        dateInfo.innerHTML = `
            <i class="bi bi-clock"></i>
            <span>${date}</span>
        `;
        
        cardBody.appendChild(sizeInfo);
        cardBody.appendChild(typeInfo);
        cardBody.appendChild(dateInfo);
        
        // 卡片底部 - 操作按钮
        const cardFooter = document.createElement('div');
        cardFooter.className = 'file-card-footer';
        
        // 修改文件信息按钮
        const editBtn = document.createElement('button');
        editBtn.className = 'btn btn-sm btn-info file-card-action-btn';
        editBtn.title = '修改文件信息';
        editBtn.setAttribute('type', 'button');
        editBtn.onclick = function(e) { 
            e.stopPropagation();
            viewFileDetail(file.id);
        };
        editBtn.innerHTML = '<i class="bi bi-pencil-square"></i>';
        cardFooter.appendChild(editBtn);
        
        // 收藏按钮
        const favoriteBtn = document.createElement('button');
        favoriteBtn.className = `btn btn-sm ${isFavorite ? 'btn-warning' : 'btn-secondary'} file-card-action-btn`;
        favoriteBtn.title = isFavorite ? '已收藏' : '收藏';
        favoriteBtn.id = `favoriteBtn-${file.id}`;
        favoriteBtn.setAttribute('type', 'button');
        favoriteBtn.onclick = function(e) { 
            e.stopPropagation();
            toggleFileFavorite(file.id, isFavorite); 
        };
        favoriteBtn.innerHTML = `<i class="bi ${isFavorite ? 'bi-star-fill' : 'bi-star'}"></i>`;
        cardFooter.appendChild(favoriteBtn);
        
        // 下载按钮
        const downloadBtn = document.createElement('button');
        downloadBtn.className = 'btn btn-sm btn-primary file-card-action-btn';
        downloadBtn.title = '下载';
        downloadBtn.setAttribute('type', 'button');
        downloadBtn.onclick = function(e) { 
            e.stopPropagation();
            downloadFile(file.id); 
        };
        downloadBtn.innerHTML = '<i class="bi bi-download"></i>';
        cardFooter.appendChild(downloadBtn);
        
        // 生成缩略图按钮（仅对图片/视频且没有缩略图时显示）
        if (isMedia && !thumbnailUuid) {
            const generateThumbnailBtn = document.createElement('button');
            generateThumbnailBtn.className = 'btn btn-sm btn-success file-card-action-btn';
            generateThumbnailBtn.title = '生成缩略图';
            generateThumbnailBtn.id = `generateThumbnailBtn-${file.id}`;
            generateThumbnailBtn.setAttribute('type', 'button');
            generateThumbnailBtn.onclick = function(e) { 
                e.stopPropagation();
                generateThumbnail(file.id, generateThumbnailBtn); 
            };
            generateThumbnailBtn.innerHTML = '<i class="bi bi-image"></i>';
            cardFooter.appendChild(generateThumbnailBtn);
        }
        
        // 删除按钮
        const deleteBtn = document.createElement('button');
        deleteBtn.className = 'btn btn-sm btn-danger file-card-action-btn';
        deleteBtn.title = '删除';
        deleteBtn.setAttribute('type', 'button');
        deleteBtn.onclick = function(e) { 
            e.stopPropagation();
            showDeleteConfirm(file.id); 
        };
        deleteBtn.innerHTML = '<i class="bi bi-trash"></i>';
        cardFooter.appendChild(deleteBtn);
        
        // 组装卡片
        card.appendChild(cardHeader);
        card.appendChild(cardBody);
        card.appendChild(cardFooter);
        
        // 添加卡片点击事件（点击卡片主体区域）
        cardHeader.addEventListener('click', function(e) {
            // 如果点击的是按钮，不触发
            if (e.target.closest('button')) {
                return;
            }
            if (isMedia) {
                previewMedia(file.id, fileName, fileMimeType);
            } else {
                viewFileDetail(file.id);
            }
        });
        
        // 将卡片添加到fragment，批量更新减少重排重绘
        fragment.appendChild(card);
    });

    // 批量添加所有卡片到容器
    cardContainer.appendChild(fragment);
}

// 搜索文件 - 使用防抖优化性能
const searchFiles = debounce(() => {
    loadFiles(1);
}, 500);

// 更新分页
function updatePagination(page, pageSize, total) {
    console.log('updatePagination called with:', { page, pageSize, total }); // 调试信息

    const pagination = document.getElementById('filesPagination');
    if (!pagination) {
        console.error('Pagination element not found!');
        return;
    }

    // 确保参数有效
    page = parseInt(page) || 1;
    pageSize = parseInt(pageSize) || 20;
    total = parseInt(total) || 0;

    const totalPages = Math.ceil(total / pageSize);
    console.log('Calculated totalPages:', totalPages); // 调试信息

    // 如果总页数小于等于1，显示简化的分页信息
    if (totalPages <= 1 && !window.forcePaginationEnabled) {
        console.log('Only 1 page or less, totalPages:', totalPages, 'total:', total, 'pageSize:', pageSize); // 调试信息

        // 如果当前页返回了完整的pageSize个文件，说明可能还有更多数据
        if (currentPageFileCount === pageSize || window.forcePaginationEnabled) {
            console.log('当前页返回了完整的', pageSize, '个文件，可能还有更多页');

            // 显示分页导航
            let html = `<li class="page-item disabled">
                <a class="page-link" href="#" onclick="return false;">上一页</a>
            </li>`;

            // 显示当前页和接下来的几页
            for (let i = Math.max(1, page - 1); i <= page + 3; i++) {
                html += `<li class="page-item ${i === page ? 'active' : ''}">
                    <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(${i});">${i}</a>
                </li>`;
            }

            html += `<li class="page-item">
                <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(${page + 1});">下一页</a>
            </li>`;

            pagination.innerHTML = html;
            console.log('显示分页导航，因为当前页是满的');
            return;
        }

        pagination.innerHTML = `
            <li class="page-item disabled">
                <span class="page-link">第 ${page} 页，共 ${totalPages} 页 (${total} 条记录)</span>
            </li>
        `;
        return;
    }

    let html = '';

    // 上一页
    if (page > 1) {
        html += `<li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(${page - 1});">上一页</a>
        </li>`;
    } else {
        html += `<li class="page-item disabled">
            <a class="page-link" href="#" onclick="return false;">上一页</a>
        </li>`;
    }

    // 页码
    for (let i = 1; i <= totalPages; i++) {
        if (i === 1 || i === totalPages || (i >= page - 2 && i <= page + 2)) {
            html += `<li class="page-item ${i === page ? 'active' : ''}">
                <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(${i});">${i}</a>
            </li>`;
        } else if (i === page - 3 || i === page + 3) {
            html += `<li class="page-item disabled"><span class="page-link">...</span></li>`;
        }
    }

    // 下一页
    if (page < totalPages) {
        html += `<li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(${page + 1});">下一页</a>
        </li>`;
    } else {
        html += `<li class="page-item disabled">
            <a class="page-link" href="#" onclick="return false;">下一页</a>
        </li>`;
    }

    pagination.innerHTML = html;
    console.log('Pagination HTML generated:', html); // 调试信息
}

// 调试函数 - 用户可以在浏览器控制台调用
function testPagination() {
    console.log('Current state:');
    console.log('- currentPage:', currentPage);
    console.log('- pageSize:', pageSize);
    console.log('- totalFiles:', totalFiles);
    console.log('- API_BASE_URL:', API_BASE_URL);

    // 手动调用更新分页
    updatePagination(currentPage, pageSize, totalFiles);
}

// 测试后端分页功能
async function testPaginationBackend() {
    console.log('测试后端分页功能...');

    const testSizes = [20, 50, 100];

    for (const size of testSizes) {
        console.log(`\n=== 测试 page_size=${size} ===`);

        // 测试第一页
        try {
            const response = await apiRequest(`${API_BASE_URL}/files?page=1&page_size=${size}`);
            if (response.ok) {
                const data = await response.json();
                const returnedCount = data.data.files ? data.data.files.length : 0;
                const total = data.data.total || 0;
                const returnedPageSize = data.data.page_size || size;
                const expectedPages = Math.ceil(total / size);
                const backendPages = Math.ceil(total / returnedPageSize);

                console.log(`page_size=${size}: 返回 ${returnedCount} 个文件, 总数=${total}`);
                console.log(`后端返回page_size: ${returnedPageSize}, 期望总页数: ${expectedPages}, 后端计算总页数: ${backendPages}`);

                if (returnedCount < size && total > size) {
                    console.log(`⚠️ 警告: 后端只返回了 ${returnedCount} 个文件，但总数是 ${total}`);
                }
            } else {
                console.log(`page_size=${size} 请求失败: ${response.status}`);
            }
        } catch (error) {
            console.log(`page_size=${size} 错误: ${error.message}`);
        }
    }
}

// 改变页面大小
function changePageSize() {
    const newPageSize = parseInt(document.getElementById('pageSizeSelect').value);
    if (newPageSize > 0) {
        pageSize = newPageSize;
        AppState.pageSize = newPageSize; // 同步更新AppState
        currentPage = 1; // 重置到第一页
        console.log('页面大小已更改为:', pageSize);
        loadFiles(1); // 重新加载第一页
    }
}

// 强制显示分页导航（用于调试）
function forceShowPagination() {
    const pagination = document.getElementById('filesPagination');
    if (!pagination) {
        console.error('分页容器未找到');
        return;
    }

    // 假设有80+条数据，显示分页导航
    const html = `
        <li class="page-item disabled">
            <a class="page-link" href="#" onclick="return false;">上一页</a>
        </li>
        <li class="page-item active">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(1);">1</a>
        </li>
        <li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(2);">2</a>
        </li>
        <li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(3);">3</a>
        </li>
        <li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(4);">4</a>
        </li>
        <li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(5);">5</a>
        </li>
        <li class="page-item">
            <a class="page-link" href="#" onclick="event.preventDefault(); loadFiles(2);">下一页</a>
        </li>
    `;

    pagination.innerHTML = html;
    console.log('已强制显示分页导航');
}

// 测试手动跳转到指定页面
function testGoToPage(pageNum) {
    console.log(`测试跳转到第 ${pageNum} 页`);
    loadFiles(pageNum);
}

// 测试获取所有文件（不使用筛选条件）
async function testGetAllFiles() {
    console.log('测试获取所有文件（无筛选条件）...');

    try {
        // 清空所有筛选条件
        document.getElementById('fileSearch').value = '';
        document.getElementById('categoryFilter').value = '';
        document.getElementById('tagFilter').value = '';

        const response = await apiRequest(`${API_BASE_URL}/files?page=1&page_size=100`);
        if (response.ok) {
            const data = await response.json();
            console.log('无筛选条件的结果:');
            console.log('- 返回文件数:', data.data.files ? data.data.files.length : 0);
            console.log('- 总文件数:', data.data.total);
            console.log('- 当前页:', data.data.page);
            console.log('- 页面大小:', data.data.page_size);

            if (data.data.files && data.data.files.length > 0) {
                console.log('前3个文件:', data.data.files.slice(0, 3).map(f => ({id: f.id, name: f.name})));
            }
        } else {
            console.log('请求失败:', response.status);
        }
    } catch (error) {
        console.log('错误:', error.message);
    }
}

// 强制显示分页（无论后端数据如何）
function forceEnablePagination() {
    console.log('强制启用分页功能...');

    // 设置一个全局标志
    window.forcePaginationEnabled = true;

    // 重新加载当前页
    loadFiles(currentPage);

    console.log('分页功能已强制启用。刷新页面后将显示分页导航。');
}

// 判断是否是图片文件
function isImageFile(file) {
    const imageExtensions = ['jpg', 'jpeg', 'png', 'gif', 'bmp', 'webp', 'svg', 'ico'];
    const imageMimeTypes = ['image/jpeg', 'image/png', 'image/gif', 'image/bmp', 'image/webp', 'image/svg+xml', 'image/x-icon'];
    
    if (file.extension && imageExtensions.includes(file.extension.toLowerCase())) {
        return true;
    }
    if (file.mime_type && imageMimeTypes.some(mime => file.mime_type.toLowerCase().startsWith(mime))) {
        return true;
    }
    return false;
}

// 判断是否是视频文件
function isVideoFile(file) {
    const videoExtensions = ['mp4', 'avi', 'mov', 'wmv', 'flv', 'webm', 'mkv', 'm4v', '3gp'];
    const videoMimeTypes = ['video/mp4', 'video/avi', 'video/quicktime', 'video/x-msvideo', 'video/x-flv', 'video/webm', 'video/x-matroska'];
    
    if (file.extension && videoExtensions.includes(file.extension.toLowerCase())) {
        return true;
    }
    if (file.mime_type && videoMimeTypes.some(mime => file.mime_type.toLowerCase().startsWith(mime))) {
        return true;
    }
    return false;
}

// 调整媒体预览模态框大小 - 自适应媒体尺寸
function adjustMediaModalSize(mediaElement) {
    const dialog = document.getElementById('mediaPreviewDialog');
    const modalContent = dialog ? dialog.querySelector('.media-preview-content') : null;
    
    if (!dialog || !mediaElement || !modalContent) return;
    
    // 获取媒体实际尺寸
    const naturalWidth = mediaElement.naturalWidth || mediaElement.videoWidth || 0;
    const naturalHeight = mediaElement.naturalHeight || mediaElement.videoHeight || 0;
    
    if (naturalWidth === 0 || naturalHeight === 0) {
        // 如果尺寸还未加载，等待加载完成
        setTimeout(() => adjustMediaModalSize(mediaElement), 100);
        return;
    }
    
    // 获取视口尺寸
    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;
    
    // header和footer现在是绝对定位的，不占用空间，只需要考虑边距
    const padding = 20; // 左右边距（减少边距，因为header/footer是覆盖的）
    const minPadding = 10; // 最小边距
    
    // 设置最大和最小尺寸（考虑视口限制）
    const maxContentWidth = viewportWidth * 0.95 - padding * 2;
    const maxContentHeight = viewportHeight * 0.95 - padding * 2;
    const minContentWidth = 300;
    const minContentHeight = 200;
    
    // 计算宽高比
    const aspectRatio = naturalWidth / naturalHeight;
    
    // 根据宽高比和限制计算内容区域尺寸
    let contentWidth, contentHeight;
    
    // 计算缩放比例
    const widthRatio = maxContentWidth / naturalWidth;
    const heightRatio = maxContentHeight / naturalHeight;
    const scale = Math.min(widthRatio, heightRatio, 1);
    
    // 应用缩放
    contentWidth = naturalWidth * scale;
    contentHeight = naturalHeight * scale;
    
    // 确保不小于最小尺寸
    if (contentWidth < minContentWidth) {
        contentWidth = minContentWidth;
        contentHeight = contentWidth / aspectRatio;
    }
    if (contentHeight < minContentHeight) {
        contentHeight = minContentHeight;
        contentWidth = contentHeight * aspectRatio;
    }
    
    // 确保不超过最大尺寸
    if (contentWidth > maxContentWidth) {
        contentWidth = maxContentWidth;
        contentHeight = contentWidth / aspectRatio;
    }
    if (contentHeight > maxContentHeight) {
        contentHeight = maxContentHeight;
        contentWidth = contentHeight * aspectRatio;
    }
    
    // 计算最终对话框尺寸（只包含媒体尺寸和最小边距）
    const finalWidth = contentWidth + padding * 2;
    const finalHeight = contentHeight + padding * 2;
    
    // 应用尺寸到对话框
    dialog.style.width = finalWidth + 'px';
    dialog.style.height = finalHeight + 'px';
    dialog.style.maxWidth = '95vw';
    dialog.style.maxHeight = '95vh';
    
    // 确保模态框内容也适应尺寸
    modalContent.style.width = '100%';
    modalContent.style.height = '100%';
}

// 媒体预览状态管理
let mediaPreviewState = {
    fileId: null,
    fileName: '',
    mimeType: '',
    mediaUrl: null,
    isVideo: false,
    zoomLevel: 1,
    rotation: 0,
    isDragging: false,
    dragStart: { x: 0, y: 0 },
    imagePosition: { x: 0, y: 0 },
    isFullscreen: false
};

// 预览媒体文件（图片或视频）- 优化版
async function previewMedia(fileId, fileName, mimeType) {
    try {
        const modalElement = document.getElementById('mediaPreviewModal');
        if (!modalElement) {
            showAlert('媒体预览模态框未找到，请确保页面包含媒体预览组件', 'danger');
            return;
        }
        
        const modal = getModalInstance(modalElement);
        if (!modal) {
            showAlert('无法初始化模态框', 'danger');
            return;
        }
        const content = document.getElementById('mediaPreviewContent');
        const title = document.getElementById('mediaPreviewTitle');
        const titleIcon = document.getElementById('mediaPreviewIcon');
        const downloadBtn = document.getElementById('mediaDownloadBtn');
        const dialog = document.getElementById('mediaPreviewDialog');
        
        // 检查关键元素是否存在
        if (!content) {
            showAlert('媒体预览内容区域未找到', 'danger');
            return;
        }
        
        // 重置状态
        mediaPreviewState = {
            fileId: fileId,
            fileName: fileName,
            mimeType: mimeType,
            mediaUrl: null,
            isVideo: isVideoFile({mime_type: mimeType}),
            zoomLevel: 1,
            rotation: 0,
            isDragging: false,
            dragStart: { x: 0, y: 0 },
            imagePosition: { x: 0, y: 0 },
            isFullscreen: false
        };
        
        // 重置对话框样式
        if (dialog) {
            dialog.style.width = '';
            dialog.style.maxWidth = '';
            dialog.style.maxHeight = '';
        }
        
        // 设置标题和图标（在顶部工具栏中）
        const titleInHeader = document.getElementById('mediaPreviewTitle');
        const titleIconInHeader = document.getElementById('mediaPreviewIcon');
        
        if (titleInHeader) {
            titleInHeader.textContent = escapeHtml(fileName);
        }
        if (titleIconInHeader) {
            titleIconInHeader.className = `bi ${mediaPreviewState.isVideo ? 'bi-play-circle' : 'bi-image'} media-title-icon`;
        }
        
        // 保存文件ID供下载使用
        if (downloadBtn) {
            downloadBtn.setAttribute('data-file-id', fileId);
        }
        
        // 显示/隐藏控制按钮组
        const imageControls = document.getElementById('imageControls');
        const videoControls = document.getElementById('videoControls');
        if (imageControls) imageControls.style.display = mediaPreviewState.isVideo ? 'none' : 'flex';
        if (videoControls) videoControls.style.display = mediaPreviewState.isVideo ? 'flex' : 'none';
        
        // 显示加载状态
        content.innerHTML = `
            <div class="media-loading">
                <div class="media-loading-spinner">
                    <div class="spinner-ring"></div>
                    <div class="spinner-ring"></div>
                    <div class="spinner-ring"></div>
                </div>
                <p class="media-loading-text">正在加载媒体...</p>
            </div>
        `;
        
        // 显示模态框
        modal.show();
        
        // 初始化事件监听器
        initMediaPreviewEvents();
        
        // 获取文件下载URL（需要带认证token）
        const downloadUrl = `${API_BASE_URL}/files/download/${fileId}`;
        
        // 创建带认证的URL（使用blob方式）
        try {
            const response = await apiRequest(downloadUrl);
            
            if (!response.ok) {
                let errorMsg = '无法加载媒体文件';
                try {
                    const errorData = await response.json();
                    errorMsg = errorData.msg || errorMsg;
                } catch (e) {
                    errorMsg = `无法加载媒体文件: ${response.status} ${response.statusText}`;
                }
                throw new Error(errorMsg);
            }
            
            const blob = await response.blob();
            mediaPreviewState.mediaUrl = URL.createObjectURL(blob);
            
            // 文件信息已在标题栏显示，无需额外更新
            
            // 根据文件类型显示
            if (mediaPreviewState.isVideo) {
                setupVideoPreview(mediaPreviewState.mediaUrl, mimeType);
            } else {
                setupImagePreview(mediaPreviewState.mediaUrl, fileName);
            }
            
            // 模态框关闭时清理
            const modalElement = document.getElementById('mediaPreviewModal');
            modalElement.addEventListener('hidden.bs.modal', function cleanup() {
                cleanupMediaPreview();
                modalElement.removeEventListener('hidden.bs.modal', cleanup);
            }, { once: true });
            
        } catch (error) {
            handleMediaError();
            console.error('加载媒体失败：', error);
        }
        
    } catch (error) {
        showAlert('预览失败：' + error.message, 'danger');
        hideModal('mediaPreviewModal');
    }
}

// 设置图片预览
function setupImagePreview(imageUrl, fileName) {
    const content = document.getElementById('mediaPreviewContent');
    if (!content) {
        console.error('mediaPreviewContent 元素未找到');
        return;
    }
    
    // 隐藏视频进度条
    const progressContainer = document.getElementById('videoProgressContainer');
    if (progressContainer) {
        progressContainer.style.display = 'none';
    }
    
    const wrapper = content;
    
    // 创建图片元素
    const img = document.createElement('img');
    img.src = imageUrl;
    img.alt = escapeHtml(fileName);
    img.style.cssText = 'max-width: 100%; max-height: 100%; object-fit: contain; display: block;';
    
    img.onerror = function() {
        URL.revokeObjectURL(mediaPreviewState.mediaUrl);
        handleMediaError();
    };
    
    img.onload = function() {
        // 图片加载成功
        // 等待一帧确保DOM更新
        requestAnimationFrame(() => {
            adjustMediaModalSize(img);
            updateZoomInfo();
        });
    };
    
    // 清空内容并添加图片
    content.innerHTML = '';
    content.appendChild(img);
    
    // 添加图片交互事件
    setupImageInteractions(img);
}

// 设置视频预览
function setupVideoPreview(videoUrl, mimeType) {
    const content = document.getElementById('mediaPreviewContent');
    if (!content) {
        console.error('mediaPreviewContent 元素未找到');
        return;
    }
    
    // 显示视频进度条
    const progressContainer = document.getElementById('videoProgressContainer');
    if (progressContainer) {
        progressContainer.style.display = 'block';
    }
    
    // 创建视频元素（不使用默认controls）
    const video = document.createElement('video');
    video.src = videoUrl;
    video.controls = false; // 使用自定义控制
    video.autoplay = true;
    video.style.cssText = 'max-width: 100%; max-height: 100%; object-fit: contain; display: block;';
    
    video.onerror = function() {
        URL.revokeObjectURL(mediaPreviewState.mediaUrl);
        handleMediaError();
    };
    
        video.onloadedmetadata = function() {
        // 等待一帧确保DOM更新
        requestAnimationFrame(() => {
            adjustMediaModalSize(video);
            updateVideoTimeDisplay(0, video.duration);
        });
    };
    
    // 清空内容并添加视频
    content.innerHTML = '';
    content.appendChild(video);
    
    // 保存视频引用
    mediaPreviewState.videoElement = video;
    
    // 设置视频控制按钮
    setupVideoControls(video);
    
    // 设置视频进度条
    setupVideoProgressBar(video);
}

// 设置图片交互
function setupImageInteractions(img) {
    const wrapper = document.getElementById('mediaPreviewContent');
    if (!wrapper || !img) return;
    
    // 鼠标滚轮缩放
    wrapper.addEventListener('wheel', function(e) {
        if (!mediaPreviewState.isVideo) {
            e.preventDefault();
            const delta = e.deltaY > 0 ? -0.1 : 0.1;
            zoomImage(delta, e.clientX, e.clientY);
        }
    }, { passive: false });
    
    // 鼠标拖拽
    let isDragging = false;
    let startX, startY, startPosX, startPosY;
    
    img.addEventListener('mousedown', function(e) {
        if (mediaPreviewState.zoomLevel > 1) {
            isDragging = true;
            startX = e.clientX;
            startY = e.clientY;
            startPosX = mediaPreviewState.imagePosition.x;
            startPosY = mediaPreviewState.imagePosition.y;
            wrapper.style.cursor = 'grabbing';
        }
    });
    
    document.addEventListener('mousemove', function(e) {
        if (isDragging && mediaPreviewState.zoomLevel > 1) {
            const deltaX = e.clientX - startX;
            const deltaY = e.clientY - startY;
            mediaPreviewState.imagePosition.x = startPosX + deltaX;
            mediaPreviewState.imagePosition.y = startPosY + deltaY;
            updateImageTransform();
        }
    });
    
    document.addEventListener('mouseup', function() {
        isDragging = false;
        wrapper.style.cursor = mediaPreviewState.zoomLevel > 1 ? 'grab' : 'zoom-in';
    });
    
    // 双击重置
    img.addEventListener('dblclick', function() {
        resetImageTransform();
    });
}

// 设置视频控制
function setupVideoControls(video) {
    const playPauseBtn = document.getElementById('playPauseBtn');
    const muteBtn = document.getElementById('muteBtn');
    const pipBtn = document.getElementById('pipBtn');
    
    if (playPauseBtn) {
        playPauseBtn.onclick = function() {
            if (video.paused) {
                video.play();
                playPauseBtn.innerHTML = '<i class="bi bi-pause-fill"></i>';
            } else {
                video.pause();
                playPauseBtn.innerHTML = '<i class="bi bi-play-fill"></i>';
            }
        };
    }
    
    if (muteBtn) {
        muteBtn.onclick = function() {
            video.muted = !video.muted;
            muteBtn.innerHTML = video.muted 
                ? '<i class="bi bi-volume-mute"></i>' 
                : '<i class="bi bi-volume-up"></i>';
        };
    }
    
    if (pipBtn && document.pictureInPictureEnabled) {
        pipBtn.style.display = 'inline-flex';
        pipBtn.onclick = function() {
            if (document.pictureInPictureElement) {
                document.exitPictureInPicture();
            } else {
                video.requestPictureInPicture();
            }
        };
    }
    
    // 监听视频播放状态
    video.addEventListener('play', function() {
        if (playPauseBtn) playPauseBtn.innerHTML = '<i class="bi bi-pause-fill"></i>';
    });
    
    video.addEventListener('pause', function() {
        if (playPauseBtn) playPauseBtn.innerHTML = '<i class="bi bi-play-fill"></i>';
    });
}

// 设置视频进度条
function setupVideoProgressBar(video) {
    const progressBar = document.getElementById('videoProgressBar');
    const progressFilled = document.getElementById('videoProgressFilled');
    const progressHandle = document.getElementById('videoProgressHandle');
    
    if (!progressBar || !progressFilled || !progressHandle) return;
    
    let isDragging = false;
    
    // 更新进度条
    function updateProgress() {
        if (!video || isNaN(video.duration) || video.duration === 0) return;
        
        const progress = (video.currentTime / video.duration) * 100;
        progressFilled.style.width = progress + '%';
        progressHandle.style.left = progress + '%';
        updateVideoTimeDisplay(video.currentTime, video.duration);
    }
    
    // 设置播放位置
    function setProgress(percent) {
        if (!video || isNaN(video.duration)) return;
        video.currentTime = (percent / 100) * video.duration;
        updateProgress();
    }
    
    // 获取点击位置百分比
    function getProgressPercent(e) {
        const rect = progressBar.getBoundingClientRect();
        const x = e.clientX - rect.left;
        const percent = Math.max(0, Math.min(100, (x / rect.width) * 100));
        return percent;
    }
    
    // 鼠标点击进度条
    progressBar.addEventListener('click', function(e) {
        if (!isDragging) {
            const percent = getProgressPercent(e);
            setProgress(percent);
        }
    });
    
    // 开始拖拽
    progressHandle.addEventListener('mousedown', function(e) {
        e.preventDefault();
        e.stopPropagation();
        isDragging = true;
        progressHandle.style.cursor = 'grabbing';
    });
    
    // 拖拽中
    document.addEventListener('mousemove', function(e) {
        if (isDragging) {
            const percent = getProgressPercent(e);
            setProgress(percent);
        }
    });
    
    // 结束拖拽
    document.addEventListener('mouseup', function() {
        if (isDragging) {
            isDragging = false;
            progressHandle.style.cursor = 'grab';
        }
    });
    
    // 触摸支持
    progressBar.addEventListener('touchstart', function(e) {
        e.preventDefault();
        const touch = e.touches[0];
        const percent = getProgressPercent(touch);
        setProgress(percent);
    });
    
    // 监听视频时间更新
    video.addEventListener('timeupdate', updateProgress);
    
    // 监听视频加载进度
    video.addEventListener('loadedmetadata', function() {
        updateVideoTimeDisplay(0, video.duration);
    });
    
    // 设置初始样式
    progressHandle.style.cursor = 'grab';
}

// 更新视频时间显示
function updateVideoTimeDisplay(currentTime, duration) {
    const currentTimeEl = document.getElementById('videoCurrentTime');
    const durationEl = document.getElementById('videoDuration');
    
    if (currentTimeEl) {
        currentTimeEl.textContent = formatTime(currentTime);
    }
    if (durationEl) {
        durationEl.textContent = formatTime(duration);
    }
}

// 格式化时间（秒转 MM:SS）
function formatTime(seconds) {
    if (isNaN(seconds) || seconds < 0) return '00:00';
    
    const mins = Math.floor(seconds / 60);
    const secs = Math.floor(seconds % 60);
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

// 初始化媒体预览事件
function initMediaPreviewEvents() {
    // 图片控制按钮
    const zoomInBtn = document.getElementById('zoomInBtn');
    const zoomOutBtn = document.getElementById('zoomOutBtn');
    const resetZoomBtn = document.getElementById('resetZoomBtn');
    const rotateBtn = document.getElementById('rotateBtn');
    const fullscreenBtn = document.getElementById('fullscreenBtn');
    
    if (zoomInBtn) {
        zoomInBtn.onclick = () => zoomImage(0.2);
    }
    
    if (zoomOutBtn) {
        zoomOutBtn.onclick = () => zoomImage(-0.2);
    }
    
    if (resetZoomBtn) {
        resetZoomBtn.onclick = () => resetImageTransform();
    }
    
    if (rotateBtn) {
        rotateBtn.onclick = () => rotateImage();
    }
    
    if (fullscreenBtn) {
        fullscreenBtn.onclick = () => toggleFullscreen();
    }
    
    // 键盘快捷键
    document.addEventListener('keydown', handleMediaPreviewKeyboard);
    
    // 全屏状态变化监听
    const modal = document.getElementById('mediaPreviewModal');
    const handleFullscreenChange = () => {
        const isFullscreen = !!(document.fullscreenElement || 
                                document.webkitFullscreenElement || 
                                document.msFullscreenElement);
        
        if (!isFullscreen && mediaPreviewState.isFullscreen) {
            modal.classList.remove('fullscreen');
            mediaPreviewState.isFullscreen = false;
            const fullscreenBtn = document.getElementById('fullscreenBtn');
            if (fullscreenBtn) {
                fullscreenBtn.innerHTML = '<i class="bi bi-fullscreen"></i>';
            }
        }
    };
    
    document.addEventListener('fullscreenchange', handleFullscreenChange);
    document.addEventListener('webkitfullscreenchange', handleFullscreenChange);
    document.addEventListener('msfullscreenchange', handleFullscreenChange);
}

// 处理键盘快捷键
function handleMediaPreviewKeyboard(e) {
    const modal = document.getElementById('mediaPreviewModal');
    if (!modal.classList.contains('show')) return;
    
    // ESC - 关闭
    if (e.key === 'Escape' && !mediaPreviewState.isFullscreen) {
        hideModal(modal);
        return;
    }
    
    // 防止在输入框中触发
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') {
        return;
    }
    
    if (mediaPreviewState.isVideo) {
        // 视频快捷键
        if (e.key === ' ') {
            e.preventDefault();
            const video = mediaPreviewState.videoElement;
            if (video) {
                const playPauseBtn = document.getElementById('playPauseBtn');
                if (playPauseBtn) playPauseBtn.click();
            }
        } else if (e.key === 'm' || e.key === 'M') {
            e.preventDefault();
            const muteBtn = document.getElementById('muteBtn');
            if (muteBtn) muteBtn.click();
        } else if (e.key === 'p' || e.key === 'P') {
            e.preventDefault();
            const pipBtn = document.getElementById('pipBtn');
            if (pipBtn && pipBtn.style.display !== 'none') pipBtn.click();
        }
    } else {
        // 图片快捷键
        if (e.key === '+' || e.key === '=') {
            e.preventDefault();
            zoomImage(0.2);
        } else if (e.key === '-' || e.key === '_') {
            e.preventDefault();
            zoomImage(-0.2);
        } else if (e.key === 'r' || e.key === 'R') {
            e.preventDefault();
            if (e.ctrlKey || e.metaKey) {
                rotateImage();
            } else {
                resetImageTransform();
            }
        }
    }
    
    // 通用快捷键
    if (e.key === 'f' || e.key === 'F') {
        e.preventDefault();
        toggleFullscreen();
    } else if ((e.ctrlKey || e.metaKey) && (e.key === 's' || e.key === 'S')) {
        e.preventDefault();
        downloadFileFromPreview();
    }
}

// 缩放图片
function zoomImage(delta, centerX, centerY) {
    if (mediaPreviewState.isVideo) return;
    
    const img = document.querySelector('#mediaPreviewContent img');
    if (!img) return;
    
    const oldZoom = mediaPreviewState.zoomLevel;
    mediaPreviewState.zoomLevel = Math.max(0.1, Math.min(5, mediaPreviewState.zoomLevel + delta));
    
    // 如果缩放级别改变，更新变换
    if (oldZoom !== mediaPreviewState.zoomLevel) {
        updateImageTransform();
        updateZoomInfo();
        
        const wrapper = document.getElementById('mediaPreviewContent');
        wrapper.style.cursor = mediaPreviewState.zoomLevel > 1 ? 'grab' : 'zoom-in';
    }
}

// 旋转图片
function rotateImage() {
    if (mediaPreviewState.isVideo) return;
    
    mediaPreviewState.rotation = (mediaPreviewState.rotation + 90) % 360;
    updateImageTransform();
}

// 重置图片变换
function resetImageTransform() {
    if (mediaPreviewState.isVideo) return;
    
    mediaPreviewState.zoomLevel = 1;
    mediaPreviewState.rotation = 0;
    mediaPreviewState.imagePosition = { x: 0, y: 0 };
    updateImageTransform();
    updateZoomInfo();
    
    const wrapper = document.getElementById('mediaPreviewContent');
    wrapper.style.cursor = 'zoom-in';
}

// 更新图片变换
function updateImageTransform() {
    const img = document.querySelector('#mediaPreviewContent img');
    if (!img) return;
    
    const transform = `scale(${mediaPreviewState.zoomLevel}) rotate(${mediaPreviewState.rotation}deg) translate(${mediaPreviewState.imagePosition.x}px, ${mediaPreviewState.imagePosition.y}px)`;
    img.style.transform = transform;
    img.classList.toggle('zoomed', mediaPreviewState.zoomLevel > 1);
}

// 切换全屏
function toggleFullscreen() {
    const modal = document.getElementById('mediaPreviewModal');
    const modalElement = modal;
    
    if (!document.fullscreenElement) {
        // 进入全屏
        if (modalElement.requestFullscreen) {
            modalElement.requestFullscreen();
        } else if (modalElement.webkitRequestFullscreen) {
            modalElement.webkitRequestFullscreen();
        } else if (modalElement.msRequestFullscreen) {
            modalElement.msRequestFullscreen();
        }
        modal.classList.add('fullscreen');
        mediaPreviewState.isFullscreen = true;
    } else {
        // 退出全屏
        if (document.exitFullscreen) {
            document.exitFullscreen();
        } else if (document.webkitExitFullscreen) {
            document.webkitExitFullscreen();
        } else if (document.msExitFullscreen) {
            document.msExitFullscreen();
        }
        modal.classList.remove('fullscreen');
        mediaPreviewState.isFullscreen = false;
    }
    
    // 更新全屏按钮图标
    const fullscreenBtn = document.getElementById('fullscreenBtn');
    if (fullscreenBtn) {
        fullscreenBtn.innerHTML = mediaPreviewState.isFullscreen 
            ? '<i class="bi bi-fullscreen-exit"></i>' 
            : '<i class="bi bi-fullscreen"></i>';
    }
}


// 清理媒体预览
function cleanupMediaPreview() {
    // 移除键盘事件监听
    document.removeEventListener('keydown', handleMediaPreviewKeyboard);
    
    // 清理URL对象
    if (mediaPreviewState.mediaUrl) {
        URL.revokeObjectURL(mediaPreviewState.mediaUrl);
    }
    
    // 隐藏视频进度条
    const progressContainer = document.getElementById('videoProgressContainer');
    if (progressContainer) {
        progressContainer.style.display = 'none';
    }
    
    // 重置状态
    mediaPreviewState = {
        fileId: null,
        fileName: '',
        mimeType: '',
        mediaUrl: null,
        isVideo: false,
        zoomLevel: 1,
        rotation: 0,
        isDragging: false,
        dragStart: { x: 0, y: 0 },
        imagePosition: { x: 0, y: 0 },
        isFullscreen: false
    };
    
    // 重置对话框样式
    const dialog = document.getElementById('mediaPreviewDialog');
    if (dialog) {
        dialog.style.width = '';
        dialog.style.maxWidth = '';
        dialog.style.maxHeight = '';
    }
    
    // 退出全屏（如果正在全屏）
    if (document.fullscreenElement) {
        if (document.exitFullscreen) {
            document.exitFullscreen();
        } else if (document.webkitExitFullscreen) {
            document.webkitExitFullscreen();
        } else if (document.msExitFullscreen) {
            document.msExitFullscreen();
        }
    }
}

// 处理媒体加载错误
function handleMediaError() {
    const content = document.getElementById('mediaPreviewContent');
    content.innerHTML = `
        <div class="media-loading">
            <i class="bi bi-exclamation-triangle" style="font-size: 4rem; color: var(--warning-color); margin-bottom: 1rem;"></i>
            <p class="media-loading-text" style="color: var(--warning-color);">无法加载媒体文件</p>
            <p style="color: rgba(255, 255, 255, 0.6); font-size: 0.875rem; margin-top: 0.5rem;">
                可能原因：文件不存在、格式不支持或权限不足
            </p>
        </div>
    `;
}

// 从预览模态框下载文件
function downloadFileFromPreview() {
    const fileId = document.getElementById('mediaDownloadBtn').getAttribute('data-file-id');
    if (fileId) {
        downloadFile(parseInt(fileId));
        hideModal('mediaPreviewModal');
    }
}

// 编辑文件信息
let currentEditingFileId = null;
let currentFileData = null;

async function viewFileDetail(fileId) {
    try {
        const response = await apiRequest(`${API_BASE_URL}/files/${fileId}`);
        let data;
        try {
            data = await response.json();
        } catch (e) {
            showAlert('服务器响应格式错误，无法获取文件详情', 'danger');
            return;
        }

        if (response.ok && data.code === 0) {
            const file = data.data;
            currentEditingFileId = fileId;
            currentFileData = file;
            const modalElement = document.getElementById('fileDetailModal');
            const modal = getModalInstance(modalElement);
            if (!modal) {
                showAlert('无法初始化模态框', 'danger');
                return;
            }
            const content = document.getElementById('fileDetailContent');

            // 从 extra_info 中提取 album 和 subject（后端已经提取到顶层）
            const album = file.extra_info && file.extra_info.album ? file.extra_info.album : '';
            const subject = file.extra_info && file.extra_info.subject ? file.extra_info.subject : '';

            content.innerHTML = `
                <form id="fileEditForm">
                    <div class="mb-3">
                        <label for="fileName" class="form-label">文件名 <span class="text-danger">*</span></label>
                        <input type="text" class="form-control" id="fileName" value="${escapeHtml(file.name)}" required maxlength="255">
                    </div>
                    <div class="mb-3">
                        <label class="form-label">文件大小</label>
                        <div class="form-control-plaintext">${formatFileSize(file.size)}</div>
                    </div>
                    <div class="mb-3">
                        <label class="form-label">文件类型</label>
                        <div class="form-control-plaintext">${file.mime_type || '未知'}</div>
                    </div>
                    <div class="mb-3">
                        <label class="form-label">MD5</label>
                        <div class="form-control-plaintext"><code>${file.hash_md5}</code></div>
                    </div>
                    <div class="mb-3">
                        <label class="form-label">上传时间</label>
                        <div class="form-control-plaintext">${new Date(file.created_at).toLocaleString('zh-CN')}</div>
                    </div>
                    <div class="mb-3">
                        <label class="form-label">更新时间</label>
                        <div class="form-control-plaintext">${new Date(file.updated_at).toLocaleString('zh-CN')}</div>
                    </div>
                    <div class="mb-3">
                        <label class="form-label">分片信息</label>
                        <div class="form-control-plaintext">
                            <small>总分片数：${file.data.chunks}</small>
                        </div>
                    </div>
                    <div class="mb-3">
                        <label for="fileAlbum" class="form-label">Album</label>
                        <input type="text" class="form-control" id="fileAlbum" value="${escapeHtml(album)}" placeholder="请输入 Album">
                        <small class="form-text text-muted">您可以修改自己的 Album 信息</small>
                    </div>
                    <div class="mb-3">
                        <label for="fileSubject" class="form-label">Subject</label>
                        <input type="text" class="form-control" id="fileSubject" value="${escapeHtml(subject)}" placeholder="请输入 Subject">
                        <small class="form-text text-muted">您可以修改自己的 Subject 信息</small>
                    </div>
                </form>
            `;

            modal.show();
        } else {
            showAlert(data.msg || '获取文件详情失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 保存文件信息
async function saveFileInfo() {
    if (!currentEditingFileId) {
        showAlert('没有正在编辑的文件', 'danger');
        return;
    }

    const fileNameInput = document.getElementById('fileName');
    const albumInput = document.getElementById('fileAlbum');
    const subjectInput = document.getElementById('fileSubject');

    if (!fileNameInput || !albumInput || !subjectInput) {
        showAlert('表单元素未找到', 'danger');
        return;
    }

    const newName = fileNameInput.value.trim();
    if (!newName) {
        showAlert('文件名不能为空', 'danger');
        return;
    }

    if (newName.length > 255) {
        showAlert('文件名长度不能超过255个字符', 'danger');
        return;
    }

    // 获取 Album 和 Subject
    const album = albumInput.value.trim();
    const subject = subjectInput.value.trim();

    // 构建更新请求
    const updateData = {};
    if (newName !== currentFileData.name) {
        updateData.name = newName;
    }
    
    // 构建 extra_info，只包含 album 和 subject
    const currentAlbum = currentFileData.extra_info && currentFileData.extra_info.album ? currentFileData.extra_info.album : '';
    const currentSubject = currentFileData.extra_info && currentFileData.extra_info.subject ? currentFileData.extra_info.subject : '';
    
    if (album !== currentAlbum || subject !== currentSubject) {
        updateData.extra_info = {
            album: album,
            subject: subject
        };
    }

    // 如果没有需要更新的内容
    if (Object.keys(updateData).length === 0) {
        showAlert('没有需要更新的内容', 'info');
        return;
    }

    try {
        const response = await apiRequest(`${API_BASE_URL}/files/${currentEditingFileId}`, {
            method: 'PATCH',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(updateData),
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('修改成功', 'success');
            // 延迟关闭模态框，确保提示能够显示
            setTimeout(() => {
                hideModal('fileDetailModal');
                // 刷新文件列表
                loadFiles();
                // 重置状态
                currentEditingFileId = null;
                currentFileData = null;
            }, 800);
        } else {
            // 失败时显示提示，但保持弹窗打开
            showAlert('修改失败：' + (data.msg || '未知错误'), 'danger');
        }
    } catch (error) {
        // 网络错误时也显示提示，保持弹窗打开
        showAlert('修改失败：网络错误 - ' + error.message, 'danger');
    }
}

// 下载文件
async function downloadFile(fileId) {
    try {
        const response = await apiRequest(`${API_BASE_URL}/files/download/${fileId}`);

        if (response.ok) {
            const blob = await response.blob();
            const url = window.URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            
            // 尝试从响应头获取文件名
            const contentDisposition = response.headers.get('Content-Disposition');
            if (contentDisposition) {
                const filenameMatch = contentDisposition.match(/filename="?(.+)"?/);
                if (filenameMatch) {
                    a.download = decodeURIComponent(filenameMatch[1]);
                }
            } else {
                a.download = `file_${fileId}`;
            }
            
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
            window.URL.revokeObjectURL(url);
            showAlert('文件下载开始', 'success');
        } else {
            let errorMsg = '下载失败';
            try {
                const data = await response.json();
                errorMsg = data.msg || errorMsg;
            } catch (e) {
                errorMsg = `下载失败: ${response.status} ${response.statusText}`;
            }
            showAlert(errorMsg, 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 生成 HLS 流文件
async function generateHLS(fileId) {
    try {
        showAlert('正在生成 HLS 流文件，请稍候...', 'info');
        const response = await apiRequest(`${API_BASE_URL}/files/${fileId}/hls`, {
            method: 'POST'
        });
        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('HLS 流文件生成成功', 'success');
            // 刷新文件列表以更新 HLS 状态
            loadFiles(currentPage);
        } else {
            showAlert(data.msg || '生成 HLS 流文件失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 播放 HLS 流
async function playHLS(fileId) {
    try {
        // 获取解密后的 m3u8 内容
        const m3u8Response = await apiRequest(`${API_BASE_URL}/files/${fileId}/hls/m3u8`);
        
        if (!m3u8Response.ok) {
            const errorData = await m3u8Response.json();
            showAlert(errorData.msg || '获取 HLS 播放内容失败', 'danger');
            return;
        }

        const m3u8Content = await m3u8Response.text();
        
        // 获取 HLS 路径信息（用于构建 TS 文件的 URL）
        const pathResponse = await apiRequest(`${API_BASE_URL}/files/${fileId}/hls`);
        const pathData = await pathResponse.json();
        
        if (!pathResponse.ok || pathData.code !== 0) {
            showAlert(pathData.msg || '获取 HLS 路径失败', 'danger');
            return;
        }

        const hlsPath = pathData.data.hls_path;
        // 获取 hls 目录路径（去掉文件名）
        // hlsPath 格式: Media/2025/11/27/{md5}/hls/playlist.m3u8.encrypted
        // hlsDir 应该是: Media/2025/11/27/{md5}/hls
        // 处理 Windows 和 Unix 路径分隔符
        const normalizedHlsPath = hlsPath.replace(/\\/g, '/');
        const hlsDir = normalizedHlsPath.substring(0, normalizedHlsPath.lastIndexOf('/'));
        
        // 调试日志（开发时使用）
        if (console && console.debug) {
            console.debug('HLS Path:', hlsPath);
            console.debug('HLS Dir:', hlsDir);
        }
        
        // 修改 m3u8 内容中的 segment 路径，使其指向正确的 API 端点
        // m3u8 中的 segment 路径是相对于 m3u8 文件的，需要转换为绝对路径
        const modifiedM3u8 = m3u8Content.split('\n').map(line => {
            // 如果是 segment 文件行（以 .ts 结尾且不是注释）
            if (line.trim().endsWith('.ts') && !line.trim().startsWith('#')) {
                // 构建完整的 segment 路径（相对于项目根目录）
                // segmentPath: Media/2025/11/27/{md5}/hls/segment_000.ts
                const segmentFileName = line.trim();
                const segmentPath = `${hlsDir}/${segmentFileName}`;
                // 转换为 API 路径（去掉 Media/ 前缀，因为静态文件服务会处理）
                // apiPath: 2025/11/27/{md5}/hls/segment_000.ts
                let apiPath = segmentPath.replace(/^Media\//, '');
                // 确保路径格式正确（处理 Windows 路径分隔符）
                apiPath = apiPath.replace(/\\/g, '/');
                // 构建完整的 URL
                const baseUrl = API_BASE_URL.replace('/api/v1', '');
                const segmentUrl = `${baseUrl}/hls/${apiPath}`;
                
                // 调试日志（开发时使用）
                if (console && console.debug) {
                    console.debug(`Segment: ${segmentFileName} -> ${segmentUrl}`);
                }
                
                return segmentUrl;
            }
            return line;
        }).join('\n');
        
        // 创建 Blob URL 用于播放
        const blob = new Blob([modifiedM3u8], { type: 'application/vnd.apple.mpegurl' });
        const blobUrl = URL.createObjectURL(blob);
        
        // 检查是否支持 HLS
        if (typeof Hls !== 'undefined' && Hls.isSupported()) {
            // 使用 hls.js 播放
            const video = document.createElement('video');
            video.controls = false; // 禁用原生控制条，使用自定义进度条
            video.style.cssText = 'max-width: 100%; max-height: 100%; object-fit: contain; display: block;';
            
            const hls = new Hls({
                // 配置 xhr 以支持认证
                xhrSetup: function(xhr, url) {
                    const accessToken = localStorage.getItem('accessToken');
                    if (accessToken) {
                        xhr.setRequestHeader('Authorization', `Bearer ${accessToken}`);
                    }
                }
            });
            
            hls.loadSource(blobUrl);
            hls.attachMedia(video);
            
            // 错误处理
            hls.on(Hls.Events.ERROR, function(event, data) {
                if (data.fatal) {
                    switch(data.type) {
                        case Hls.ErrorTypes.NETWORK_ERROR:
                            showAlert('HLS 网络错误，尝试恢复...', 'warning');
                            hls.startLoad();
                            break;
                        case Hls.ErrorTypes.MEDIA_ERROR:
                            showAlert('HLS 媒体错误，尝试恢复...', 'warning');
                            hls.recoverMediaError();
                            break;
                        default:
                            showAlert('HLS 播放错误', 'danger');
                            hls.destroy();
                            URL.revokeObjectURL(blobUrl);
                            break;
                    }
                }
            });
            
            // 创建模态框显示视频
            const modalContent = document.getElementById('mediaPreviewContent');
            if (modalContent) {
                modalContent.innerHTML = '';
                modalContent.appendChild(video);
                
                // 更新标题
                document.getElementById('mediaPreviewTitle').textContent = 'HLS 视频播放';
                document.getElementById('mediaPreviewIcon').className = 'bi bi-play-circle media-title-icon';
                
                // 显示视频控制按钮
                document.getElementById('videoControls').style.display = 'flex';
                document.getElementById('imageControls').style.display = 'none';
                document.getElementById('videoProgressContainer').style.display = 'flex';
                
                // 显示模态框
                const modalElement = document.getElementById('mediaPreviewModal');
                const modal = getModalInstance(modalElement);
                if (!modal) {
                    showAlert('无法初始化模态框', 'danger');
                    return;
                }
                
                // 模态框关闭时清理资源
                const modalEl = modal._element || modalElement;
                modalEl.addEventListener('hidden.bs.modal', function() {
                    hls.destroy();
                    URL.revokeObjectURL(blobUrl);
                }, { once: true });
                
                modal.show();
                
                // 设置视频控制
                setupVideoControls(video);
                setupVideoProgressBar(video);
                
                // 调整模态框大小
                video.addEventListener('loadedmetadata', function() {
                    adjustMediaModalSize(video);
                });
            } else {
                // 如果没有模态框，清理资源
                URL.revokeObjectURL(blobUrl);
                showAlert('无法找到播放容器', 'danger');
            }
        } else if (video.canPlayType && video.canPlayType('application/vnd.apple.mpegurl')) {
            // 原生 HLS 支持（Safari）- 但需要直接URL，不能使用Blob
            // 对于Safari，我们需要提供直接的m3u8 URL
            showAlert('Safari 浏览器需要使用直接 URL，功能开发中', 'info');
        } else {
            // 不支持 HLS
            showAlert('您的浏览器不支持 HLS 播放', 'warning');
            URL.revokeObjectURL(blobUrl);
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// 切换收藏状态（收藏/取消收藏）
async function toggleFileFavorite(fileId, isFavorite) {
    // 获取按钮元素，防止重复点击
    const button = document.getElementById(`favoriteBtn-${fileId}`);
    if (!button) {
        showAlert('无法找到收藏按钮', 'danger');
        return;
    }
    
    // 检查按钮是否正在处理中
    if (button.disabled) {
        return; // 正在处理中，忽略重复点击
    }
    
    // 禁用按钮，防止重复点击
    button.disabled = true;
    const originalTitle = button.title;
    button.title = '处理中...';
    
    try {
        let response;
        let successMessage;
        
        if (isFavorite) {
            // 取消收藏 - 调用 DELETE API
            response = await apiRequest(`${API_BASE_URL}/files/${fileId}/favorite`, {
                method: 'DELETE'
            });
            successMessage = '已取消收藏';
        } else {
            // 添加收藏 - 调用 POST API
            response = await apiRequest(`${API_BASE_URL}/files/${fileId}/favorite`, {
                method: 'POST'
            });
            successMessage = '已添加到收藏';
        }

        const data = await response.json();

        if (response.ok && data.code === 0) {
            // 更新UI显示
            updateFavoriteButton(fileId, !isFavorite);
            showAlert(successMessage, 'success');
        } else {
            // 处理错误情况
            const errorMsg = data.msg || '操作失败';
            showAlert(errorMsg, 'danger');
            
            // 如果是404错误（收藏不存在），仍然更新UI状态（可能状态不同步）
            if (response.status === 404 && isFavorite) {
                console.warn('收藏记录不存在，但更新UI状态');
                updateFavoriteButton(fileId, false);
            }
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
        console.error('收藏操作失败：', error);
    } finally {
        // 恢复按钮状态
        button.disabled = false;
        button.title = originalTitle;
    }
}

// 更新收藏按钮状态
function updateFavoriteButton(fileId, isFavorite) {
    const button = document.getElementById(`favoriteBtn-${fileId}`);
    if (!button) return;
    
    const icon = button.querySelector('i');
    if (!icon) return;
    
    // 更新按钮样式
    if (isFavorite) {
        button.classList.remove('btn-secondary');
        button.classList.add('btn-warning');
        button.title = '已收藏';
        icon.className = 'bi bi-star-fill';
    } else {
        button.classList.remove('btn-warning');
        button.classList.add('btn-secondary');
        button.title = '收藏';
        icon.className = 'bi bi-star';
    }
    
    // 更新onclick事件
    button.setAttribute('onclick', `toggleFileFavorite(${fileId}, ${isFavorite})`);
    
    // 确保按钮可用
    button.disabled = false;
}

// 添加收藏（保留向后兼容）
async function addFileFavorite(fileId) {
    await toggleFileFavorite(fileId, false);
}

// 生成缩略图
async function generateThumbnail(fileId, button) {
    if (!button) {
        button = document.getElementById(`generateThumbnailBtn-${fileId}`);
    }
    
    if (!button) {
        showAlert('无法找到生成缩略图按钮', 'danger');
        return;
    }
    
    // 禁用按钮，防止重复点击
    if (button.disabled) {
        return;
    }
    
    button.disabled = true;
    const originalHTML = button.innerHTML;
    button.innerHTML = '<i class="bi bi-hourglass-split"></i>';
    button.title = '生成中...';
    
    try {
        const response = await apiRequest(`${API_BASE_URL}/files/${fileId}/thumbnail`, {
            method: 'POST'
        });
        
        const data = await response.json();
        
        if (response.ok && data.code === 0) {
            showAlert('缩略图生成成功！', 'success');
            // 刷新文件列表以显示缩略图
            loadFiles(currentPage);
        } else {
            showAlert(data.msg || '生成缩略图失败', 'danger');
            // 恢复按钮状态
            button.disabled = false;
            button.innerHTML = originalHTML;
            button.title = '生成缩略图';
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
        // 恢复按钮状态
        button.disabled = false;
        button.innerHTML = originalHTML;
        button.title = '生成缩略图';
    }
}

// 删除文件
// 显示删除确认模态框
function showDeleteConfirm(fileId) {
    const modalElement = document.getElementById('deleteConfirmModal');
    if (!modalElement) {
        showAlert('删除确认模态框未找到', 'danger');
        return;
    }
    
    const modal = getModalInstance(modalElement);
    if (!modal) {
        showAlert('无法初始化模态框', 'danger');
        return;
    }
    
    const confirmBtn = document.getElementById('confirmDeleteBtn');
    if (!confirmBtn) {
        showAlert('确认按钮未找到', 'danger');
        return;
    }
    
    // 移除之前的事件监听器
    const newConfirmBtn = confirmBtn.cloneNode(true);
    confirmBtn.parentNode.replaceChild(newConfirmBtn, confirmBtn);
    
    // 添加确认删除事件
    newConfirmBtn.addEventListener('click', async function() {
        await deleteFile(fileId, modalElement);
    });
    
    modal.show();
}

async function deleteFile(fileId, modalElement = null) {
    try {
        const response = await apiRequest(`${API_BASE_URL}/files/${fileId}`, {
            method: 'DELETE'
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('文件已删除', 'success');
            // 操作成功后关闭弹窗
            if (modalElement) {
                hideModal(modalElement);
            }
            loadFiles(currentPage);
        } else {
            showAlert(data.msg || '删除失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// ========== 文件上传相关 ==========

// 上传文件（分片上传，支持多文件）
async function uploadFile() {
    console.log('uploadFile 函数被调用');
    const fileInput = document.getElementById('fileInput');
    
    if (!fileInput) {
        console.error('fileInput 元素未找到');
        showAlert('文件输入框未找到', 'danger');
        return;
    }
    
    // 优先使用文件预览列表中的文件（如果存在）
    let files;
    if (typeof window.selectedFiles !== 'undefined' && window.selectedFiles && window.selectedFiles.length > 0) {
        files = window.selectedFiles;
        console.log('使用 window.selectedFiles，文件数量：', files.length);
    } else {
        files = Array.from(fileInput.files);
        console.log('使用 fileInput.files，文件数量：', files.length);
    }
    
    console.log('选择的文件数量：', files.length);

    if (files.length === 0) {
        showAlert('请选择文件', 'warning');
        return;
    }

    const uploadBtn = document.getElementById('uploadBtn');
    const cancelBtn = document.getElementById('cancelBtn');
    const queueDiv = document.getElementById('uploadQueue');
    const statusDiv = document.getElementById('uploadStatus');

    if (!uploadBtn || !cancelBtn || !queueDiv || !statusDiv) {
        console.error('上传相关元素未找到', { uploadBtn, cancelBtn, queueDiv, statusDiv });
        showAlert('页面元素未找到，请刷新页面重试', 'danger');
        return;
    }

    // 获取分类和标签
    // 获取选中的分类和标签（从徽章中获取）
    const categoryIds = getSelectedCategoryIds();
    const tagIds = getSelectedTagIds();

    // 检查是否是文件夹上传（通过检查文件是否有相对路径且包含'/'）
    const isFolderUpload = files.some(file => {
        const path = file.relativePath || file.webkitRelativePath || '';
        return path.includes('/');
    });

    // 清空队列显示
    queueDiv.innerHTML = '';
    
    // 创建上传队列项，为每个文件单独设置extraInfo
    uploadQueue = files.map((file, index) => {
        let album = '';
        let subject = '';
        
        if (isFolderUpload) {
            // 文件夹上传：从文件对象的album和subject属性获取
            album = file.album || '';
            subject = file.subject || '';
        } else {
            // 普通文件上传：从输入框获取
            const albumInput = document.getElementById('albumInput');
            const subjectInput = document.getElementById('subjectInput');
            album = albumInput ? albumInput.value.trim() : '';
            subject = subjectInput ? subjectInput.value.trim() : '';
        }
        
        // 构建 extra_info 对象
        // 确保 album 和 subject 键始终存在，即使值为空字符串
        const extraInfo = {
            album: album,
            subject: subject
        };
        
        return {
            file: file,
            index: index,
            status: 'pending', // pending, uploading, success, error
            progress: 0,
            uploadId: null,
            controller: null,
            element: null,
            extraInfo: extraInfo
        };
    });

    // 为每个文件创建进度显示
    uploadQueue.forEach((item, index) => {
        const fileItem = document.createElement('div');
        fileItem.className = 'upload-item mb-2';
        fileItem.id = `upload-item-${index}`;
        const fileSize = formatFileSize(item.file.size);
        fileItem.innerHTML = `
            <div class="d-flex justify-content-between align-items-center mb-1">
                <div class="d-flex align-items-center gap-2" style="flex: 1; min-width: 0;">
                    <i class="bi ${getFileIcon(item.file.name.split('.').pop() || '')} text-primary"></i>
                    <span class="upload-filename" title="${escapeHtml(item.file.name)}">${escapeHtml(item.file.name)}</span>
                    <small class="text-muted">(${fileSize})</small>
                </div>
                <span class="upload-status-badge badge bg-secondary">等待中</span>
            </div>
            <div class="progress" style="height: 20px;">
                <div class="progress-bar progress-bar-striped progress-bar-animated" 
                     role="progressbar" 
                     style="width: 0%" 
                     id="progress-${index}">0%</div>
            </div>
        `;
        queueDiv.appendChild(fileItem);
        item.element = fileItem;
    });

    uploadBtn.disabled = true;
    uploadBtn.innerHTML = '<i class="bi bi-hourglass-split"></i> 上传中...';
    cancelBtn.style.display = 'inline-block';
    isUploading = true;

    // 依次上传每个文件
    for (let i = 0; i < uploadQueue.length; i++) {
        if (!isUploading) {
            break; // 如果取消了上传，停止处理队列
        }
        // 使用每个文件自己的extraInfo
        await uploadSingleFile(uploadQueue[i], categoryIds, tagIds, uploadQueue[i].extraInfo);
    }

    // 检查是否所有文件都上传完成
    const allSuccess = uploadQueue.every(item => item.status === 'success');
    const hasError = uploadQueue.some(item => item.status === 'error');

    if (allSuccess) {
        statusDiv.innerHTML = '<span class="upload-status success">所有文件上传成功！</span>';
        document.getElementById('uploadForm').reset();
        // 清空文件预览列表（如果存在）
        if (typeof window.clearFiles === 'function') {
            window.clearFiles();
        }
        // 上传成功后跳转到文件列表页面
        setTimeout(() => {
            window.location.href = 'files.html';
        }, 1500);
    } else if (hasError) {
        const successCount = uploadQueue.filter(item => item.status === 'success').length;
        statusDiv.innerHTML = `<span class="upload-status error">上传完成：${successCount}/${uploadQueue.length} 个文件成功</span>`;
    }

    uploadBtn.disabled = false;
    uploadBtn.innerHTML = '<i class="bi bi-upload"></i> 开始上传';
    cancelBtn.style.display = 'none';
    isUploading = false;
}

// 上传单个文件
async function uploadSingleFile(item, categoryIds, tagIds, extraInfo) {
    const { file, index } = item;
    const statusBadge = item.element.querySelector('.upload-status-badge');
    const progressBar = item.element.querySelector('.progress-bar');

    try {
        item.status = 'uploading';
        statusBadge.textContent = '计算MD5中...';
        statusBadge.className = 'upload-status-badge badge bg-info';

        // 计算文件MD5
        const md5 = await calculateFileMD5(file);
        
        statusBadge.textContent = '初始化中...';

        // 计算分片数量（每片5MB）
        const chunkSize = 5 * 1024 * 1024;
        const chunks = Math.ceil(file.size / chunkSize);

        item.controller = new AbortController();

        // 构建初始化请求体
        const initBody = {
            name: file.name,
            size: file.size,
            chunks: chunks,
            hash_md5: md5
        };

        // 添加 extra_info 到初始化请求中（始终包含 album 和 subject 键）
        initBody.extra_info = extraInfo;

        // 1. 初始化上传
        const initResponse = await apiRequest(`${API_BASE_URL}/files/chunk/init`, {
            method: 'POST',
            body: JSON.stringify(initBody),
            signal: item.controller.signal
        });

        let initData;
        try {
            initData = await initResponse.json();
        } catch (e) {
            throw new Error('服务器响应格式错误，无法解析');
        }

        if (!initResponse.ok || initData.code !== 0) {
            // 如果是401错误，可能是token问题，提示用户重新登录
            if (initResponse.status === 401) {
                showAlert('登录已过期，请重新登录', 'warning');
                logout();
            }
            throw new Error(initData.msg || '初始化上传失败');
        }

        // 检查是否是秒传
        if (initData.data.upload_id.startsWith('existing:')) {
            // 秒传时也需要调用 complete_upload 来添加分类、标签和更新 extra_info
            statusBadge.textContent = '处理中...';
            statusBadge.className = 'upload-status-badge badge bg-warning';
            
            // 获取是否生成缩略图选项
            const generateThumbnailCheck = document.getElementById('generateThumbnailCheck');
            const generateThumbnail = generateThumbnailCheck ? generateThumbnailCheck.checked : true;

            // 构建完成上传请求体
            const completeBody = {
                upload_id: initData.data.upload_id,
                category_ids: categoryIds.length > 0 ? categoryIds : null,
                tag_ids: tagIds.length > 0 ? tagIds : null,
                extra_info: extraInfo,
                generate_thumbnail: generateThumbnail
            };

            try {
                const completeResponse = await apiRequest(`${API_BASE_URL}/files/chunk/complete`, {
                    method: 'POST',
                    body: JSON.stringify(completeBody),
                    signal: item.controller.signal
                });

                let completeData;
                try {
                    completeData = await completeResponse.json();
                } catch (e) {
                    throw new Error('服务器响应格式错误，无法解析完成上传的响应');
                }

                if (!completeResponse.ok || completeData.code !== 0) {
                    // 如果是401错误，可能是token问题，提示用户重新登录
                    if (completeResponse.status === 401) {
                        showAlert('登录已过期，请重新登录', 'warning');
                        logout();
                    }
                    throw new Error(completeData.msg || '完成上传失败');
                }

                item.status = 'success';
                item.progress = 100;
                progressBar.style.width = '100%';
                progressBar.textContent = '100%';
                progressBar.classList.remove('progress-bar-animated');
                statusBadge.textContent = '秒传成功';
                statusBadge.className = 'upload-status-badge badge bg-success';
            } catch (error) {
                item.status = 'error';
                statusBadge.textContent = '秒传处理失败';
                statusBadge.className = 'upload-status-badge badge bg-danger';
                throw error;
            }
            return;
        }

        item.uploadId = initData.data.upload_id;
        statusBadge.textContent = '上传中...';
        statusBadge.className = 'upload-status-badge badge bg-primary';

        // 2. 上传所有分片
        for (let i = 0; i < chunks; i++) {
            if (item.controller.signal.aborted) {
                throw new Error('上传已取消');
            }

            const start = i * chunkSize;
            const end = Math.min(start + chunkSize, file.size);
            const chunk = file.slice(start, end);

            const formData = new FormData();
            formData.append('upload_id', item.uploadId);
            formData.append('chunk_index', i.toString());
            formData.append('file', chunk);

            // 分片上传使用fetch而不是apiRequest，因为需要发送FormData
            // 需要手动处理401错误和token刷新
            let chunkResponse = await fetch(`${API_BASE_URL}/files/chunk/upload`, {
                method: 'POST',
                headers: {
                    'Authorization': `Bearer ${accessToken}`
                },
                body: formData,
                signal: item.controller.signal
            });

            // 如果401，尝试刷新token后重试
            if (chunkResponse.status === 401) {
                const refreshed = await refreshAccessToken();
                if (refreshed) {
                    // 重新创建FormData（FormData不能重复使用）
                    const retryFormData = new FormData();
                    retryFormData.append('upload_id', item.uploadId);
                    retryFormData.append('chunk_index', i.toString());
                    retryFormData.append('file', chunk);
                    
                    chunkResponse = await fetch(`${API_BASE_URL}/files/chunk/upload`, {
                        method: 'POST',
                        headers: {
                            'Authorization': `Bearer ${accessToken}`
                        },
                        body: retryFormData,
                        signal: item.controller.signal
                    });
                }
            }

            if (!chunkResponse.ok) {
                let errorData;
                try {
                    errorData = await chunkResponse.json();
                } catch (e) {
                    throw new Error(`分片 ${i + 1} 上传失败: ${chunkResponse.status} ${chunkResponse.statusText}`);
                }
                // 如果是401错误，可能是token问题，提示用户重新登录
                if (chunkResponse.status === 401) {
                    showAlert('登录已过期，请重新登录', 'warning');
                    logout();
                }
                throw new Error(errorData.msg || `分片 ${i + 1} 上传失败`);
            }

            // 更新进度
            const progress = Math.round(((i + 1) / chunks) * 100);
            item.progress = progress;
            progressBar.style.width = progress + '%';
            progressBar.textContent = progress + '%';
        }

        // 3. 完成上传（验证文件完整性）
        statusBadge.textContent = '验证中...';
        statusBadge.className = 'upload-status-badge badge bg-warning';

        // 获取是否生成缩略图选项
        const generateThumbnailCheck = document.getElementById('generateThumbnailCheck');
        const generateThumbnail = generateThumbnailCheck ? generateThumbnailCheck.checked : true;

        // 构建完成上传请求体
        const completeBody = {
            upload_id: item.uploadId,
            category_ids: categoryIds.length > 0 ? categoryIds : null,
            tag_ids: tagIds.length > 0 ? tagIds : null,
            generate_thumbnail: generateThumbnail
        };

        // 如果有 extra_info，添加到完成请求中（用于覆盖或补充）
        if (extraInfo && Object.keys(extraInfo).length > 0) {
            completeBody.extra_info = extraInfo;
        }

        const completeResponse = await apiRequest(`${API_BASE_URL}/files/chunk/complete`, {
            method: 'POST',
            body: JSON.stringify(completeBody),
            signal: item.controller.signal
        });

        let completeData;
        try {
            completeData = await completeResponse.json();
        } catch (e) {
            throw new Error('服务器响应格式错误，无法解析完成上传的响应');
        }

        if (!completeResponse.ok || completeData.code !== 0) {
            // 如果是401错误，可能是token问题，提示用户重新登录
            if (completeResponse.status === 401) {
                showAlert('登录已过期，请重新登录', 'warning');
                logout();
            }
            throw new Error(completeData.msg || '完成上传失败');
        }

        item.status = 'success';
        progressBar.classList.remove('progress-bar-animated');
        statusBadge.textContent = '上传成功';
        statusBadge.className = 'upload-status-badge badge bg-success';

    } catch (error) {
        item.status = 'error';
        progressBar.classList.remove('progress-bar-animated');
        progressBar.classList.add('bg-danger');
        
        if (error.name === 'AbortError' || error.message.includes('取消')) {
            statusBadge.textContent = '已取消';
            statusBadge.className = 'upload-status-badge badge bg-secondary';
        } else {
            statusBadge.textContent = '上传失败';
            statusBadge.className = 'upload-status-badge badge bg-danger';
            console.error(`文件 ${file.name} 上传失败:`, error);
        }
    }
}

// 取消上传
function cancelUpload() {
    isUploading = false;
    
    // 取消所有正在上传的文件
    uploadQueue.forEach(item => {
        if (item.controller && item.status === 'uploading') {
            item.controller.abort();
        }
    });
    
    uploadQueue = [];
    document.getElementById('uploadQueue').innerHTML = '';
    document.getElementById('uploadStatus').innerHTML = '<span class="upload-status error">上传已取消</span>';
    document.getElementById('uploadBtn').disabled = false;
    document.getElementById('cancelBtn').style.display = 'none';
}

// 计算文件MD5
function calculateFileMD5(file) {
    return new Promise((resolve, reject) => {
        const spark = new SparkMD5.ArrayBuffer();
        const fileReader = new FileReader();
        const chunkSize = 2 * 1024 * 1024; // 2MB chunks
        let currentChunk = 0;
        const chunks = Math.ceil(file.size / chunkSize);

        fileReader.onload = function(e) {
            spark.append(e.target.result);
            currentChunk++;

            if (currentChunk < chunks) {
                loadNext();
            } else {
                resolve(spark.end());
            }
        };

        fileReader.onerror = function() {
            reject(new Error('文件读取失败'));
        };

        function loadNext() {
            const start = currentChunk * chunkSize;
            const end = Math.min(start + chunkSize, file.size);
            fileReader.readAsArrayBuffer(file.slice(start, end));
        }

        loadNext();
    });
}

// ========== 分类管理相关 ==========

// 加载分类列表
async function loadCategories() {
    try {
        const response = await apiRequest(`${API_BASE_URL}/categories`);
        const data = await response.json();

        if (response.ok && data.code === 0) {
            const categories = data.data || [];
            // 只在存在对应元素时才显示分类列表
            if (document.getElementById('categoriesList')) {
                displayCategories(categories);
            }
            // 填充分类筛选器和上传区域的分类
            populateCategoryFilters(categories);
            return categories;
        } else {
            console.error('加载分类失败:', data.msg || '未知错误');
            throw new Error(data.msg || '加载分类失败');
        }
    } catch (error) {
        console.error('加载分类失败：', error);
        throw error;
    }
}

// 显示分类列表
function displayCategories(categories) {
    const list = document.getElementById('categoriesList');

    if (categories.length === 0) {
        list.innerHTML = '<div class="empty-state w-100"><i class="bi bi-folder-x"></i><p>暂无分类</p></div>';
        return;
    }

    list.innerHTML = categories.map(cat => {
        const nameEscaped = escapeHtml(cat.name);
        const nameJsEscaped = nameEscaped.replace(/'/g, "\\'");
        const descEscaped = cat.description ? escapeHtml(cat.description) : '';
        const descJsEscaped = descEscaped.replace(/'/g, "\\'").replace(/\n/g, '\\n');
        // 为分类生成一个颜色（基于ID或名称）
        const categoryColor = generateColorFromString(cat.name + cat.id);
        return `
        <div class="category-badge" style="border-left: 4px solid ${categoryColor}">
            <span class="category-color" style="background-color: ${categoryColor}"></span>
            <span class="category-name-text">${nameEscaped}</span>
            <button class="btn btn-sm btn-link p-0 ms-2" onclick="showEditCategoryModal(${cat.id}, '${nameJsEscaped}', ${cat.parent_id || 'null'}, '${descJsEscaped}', ${cat.sort_order})" title="编辑">
                <i class="bi bi-pencil"></i>
            </button>
            <button class="btn btn-sm btn-link p-0 text-danger" onclick="showDeleteCategoryModal(${cat.id}, '${nameJsEscaped}')" title="删除">
                <i class="bi bi-trash"></i>
            </button>
        </div>
        `;
    }).join('');
}

// 填充分类筛选器
function populateCategoryFilters(categories, excludeId = null) {
    if (!categories) {
        categories = [];
    }
    
    const categoryFilter = document.getElementById('categoryFilter');
    const uploadCategories = document.getElementById('uploadCategories');
    const categoryParent = document.getElementById('categoryParent');
    const editCategoryParent = document.getElementById('editCategoryParent');

    const filteredCategories = excludeId 
        ? categories.filter(cat => cat.id !== excludeId)
        : categories;

    const options = filteredCategories.map(cat => 
        `<option value="${cat.id}">${escapeHtml(cat.name)}</option>`
    ).join('');

    if (categoryFilter) {
        categoryFilter.innerHTML = '<option value="">所有分类</option>' + categories.map(cat => 
            `<option value="${cat.id}">${escapeHtml(cat.name)}</option>`
        ).join('');
    }
    if (uploadCategories) {
        // 上传区域的分类显示为徽章
        if (categories.length === 0) {
            uploadCategories.innerHTML = '<div class="text-muted"><i class="bi bi-info-circle"></i> 暂无分类，请先创建分类</div>';
        } else {
            uploadCategories.innerHTML = categories.map(cat => {
                const nameEscaped = escapeHtml(cat.name);
                const categoryColor = generateColorFromString(cat.name + cat.id);
                return `
                <div class="upload-category-badge" data-category-id="${cat.id}" onclick="toggleCategorySelection(${cat.id})">
                    <span class="category-color" style="background-color: ${categoryColor}"></span>
                    <span class="category-name-text">${nameEscaped}</span>
                </div>
                `;
            }).join('');
        }
    }
    if (categoryParent) {
        categoryParent.innerHTML = '<option value="">无父分类</option>' + options;
    }
    if (editCategoryParent) {
        editCategoryParent.innerHTML = '<option value="">无父分类</option>' + options;
    }
}

// 显示添加分类模态框
function showAddCategoryModal() {
    document.getElementById('addCategoryForm').reset();
    document.getElementById('categoryParent').value = '';
    loadCategories(); // 刷新父分类选项
    showModal('addCategoryModal');
}

// 添加分类
async function addCategory() {
    const name = document.getElementById('categoryName').value;
    const parentId = document.getElementById('categoryParent').value || null;
    const description = document.getElementById('categoryDescription').value || null;
    const sortOrder = parseInt(document.getElementById('categorySortOrder').value) || 0;

    try {
        const response = await apiRequest(`${API_BASE_URL}/categories`, {
            method: 'POST',
            body: JSON.stringify({
                name,
                parent_id: parentId ? parseInt(parentId) : null,
                description,
                sort_order: sortOrder
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('添加成功', 'success');
            // 延迟关闭模态框，确保提示能够显示
            setTimeout(() => {
                hideModal('addCategoryModal');
                loadCategories();
            }, 800);
        } else {
            // 失败时显示提示，但保持弹窗打开
            showAlert('添加失败：' + (data.msg || '未知错误'), 'danger');
        }
    } catch (error) {
        // 网络错误时也显示提示，保持弹窗打开
        showAlert('添加失败：网络错误 - ' + error.message, 'danger');
    }
}

// 显示编辑分类模态框
async function showEditCategoryModal(id, name, parentId, description, sortOrder) {
    document.getElementById('editCategoryId').value = id;
    document.getElementById('editCategoryName').value = name;
    document.getElementById('editCategoryDescription').value = description || '';
    document.getElementById('editCategorySortOrder').value = sortOrder || 0;
    
    // 加载并填充父分类选项（排除当前分类）
    const categories = await loadCategories();
    populateCategoryFilters(categories, id);
    
    // 设置当前父分类
    const parentSelect = document.getElementById('editCategoryParent');
    if (parentId && parentId !== 'null' && parentId !== null && parentId !== '') {
        parentSelect.value = parentId;
    } else {
        parentSelect.value = '';
    }
    
    showModal('editCategoryModal');
}

// 更新分类
async function updateCategory() {
    const id = document.getElementById('editCategoryId').value;
    const name = document.getElementById('editCategoryName').value;
    const parentId = document.getElementById('editCategoryParent').value || null;
    const description = document.getElementById('editCategoryDescription').value || null;
    const sortOrder = parseInt(document.getElementById('editCategorySortOrder').value) || 0;

    if (!name.trim()) {
        showAlert('分类名称不能为空', 'warning');
        return;
    }

    try {
        const response = await apiRequest(`${API_BASE_URL}/categories/${id}`, {
            method: 'PATCH',
            body: JSON.stringify({
                name: name.trim(),
                parent_id: parentId ? parseInt(parentId) : null,
                description: description ? description.trim() : null,
                sort_order: sortOrder
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('修改成功', 'success');
            // 延迟关闭模态框，确保提示能够显示
            setTimeout(() => {
                hideModal('editCategoryModal');
                loadCategories();
            }, 800);
        } else {
            // 失败时显示提示，但保持弹窗打开
            showAlert('修改失败：' + (data.msg || '未知错误'), 'danger');
        }
    } catch (error) {
        // 网络错误时也显示提示，保持弹窗打开
        showAlert('修改失败：网络错误 - ' + error.message, 'danger');
    }
}

// 显示删除分类确认模态框
function showDeleteCategoryModal(id, name) {
    document.getElementById('deleteConfirmMessage').innerHTML = 
        `确定要删除分类 <strong>"${escapeHtml(name)}"</strong> 吗？<br><small class="text-muted">此操作不可撤销，如果该分类有子分类，将无法删除。</small>`;
    
    const confirmBtn = document.getElementById('confirmDeleteBtn');
    const modalElement = document.getElementById('deleteConfirmModal');
    
    // 移除之前的事件监听器
    const newConfirmBtn = confirmBtn.cloneNode(true);
    confirmBtn.parentNode.replaceChild(newConfirmBtn, confirmBtn);
    
    newConfirmBtn.addEventListener('click', async function() {
        await deleteCategory(id, modalElement);
    });
    
    showModal('deleteConfirmModal');
}

// 删除分类
async function deleteCategory(id, modalElement = null) {
    try {
        const response = await apiRequest(`${API_BASE_URL}/categories/${id}`, {
            method: 'DELETE'
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('分类已删除', 'success');
            // 操作成功后关闭弹窗
            if (modalElement) {
                hideModal(modalElement);
            }
            loadCategories();
        } else {
            showAlert(data.msg || '删除失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// ========== 标签管理相关 ==========

// 加载标签列表
async function loadTags() {
    try {
        const response = await apiRequest(`${API_BASE_URL}/tags`);
        const data = await response.json();

        if (response.ok && data.code === 0) {
            const tags = data.data || [];
            // 只在存在对应元素时才显示标签列表
            if (document.getElementById('tagsList')) {
                displayTags(tags);
            }
            // 填充标签筛选器和上传区域的标签
            populateTagFilters(tags);
            return tags;
        } else {
            console.error('加载标签失败:', data.msg || '未知错误');
            throw new Error(data.msg || '加载标签失败');
        }
    } catch (error) {
        console.error('加载标签失败：', error);
        throw error;
    }
}

// 显示标签列表
function displayTags(tags) {
    const list = document.getElementById('tagsList');

    if (tags.length === 0) {
        list.innerHTML = '<div class="empty-state w-100"><i class="bi bi-tag"></i><p>暂无标签</p></div>';
        return;
    }

    list.innerHTML = tags.map(tag => {
        const nameEscaped = escapeHtml(tag.name);
        const nameJsEscaped = nameEscaped.replace(/'/g, "\\'");
        const color = tag.color || '#007bff';
        const colorEscaped = color.replace(/'/g, "\\'");
        return `
        <div class="tag-badge" style="border-left: 4px solid ${color}; background-color: ${color}20;">
            <span class="tag-color" style="background-color: ${color}"></span>
            <span class="tag-name-text" style="color: ${color};">${nameEscaped}</span>
            <button class="btn btn-sm btn-link p-0 ms-2" onclick="showEditTagModal(${tag.id}, '${nameJsEscaped}', '${colorEscaped}')" title="编辑">
                <i class="bi bi-pencil"></i>
            </button>
            <button class="btn btn-sm btn-link p-0 text-danger" onclick="showDeleteTagModal(${tag.id}, '${nameJsEscaped}')" title="删除">
                <i class="bi bi-trash"></i>
            </button>
        </div>
        `;
    }).join('');
}

// 填充标签筛选器
function populateTagFilters(tags) {
    if (!tags) {
        tags = [];
    }
    
    const tagFilter = document.getElementById('tagFilter');
    const uploadTags = document.getElementById('uploadTags');

    const options = tags.map(tag => 
        `<option value="${tag.id}">${escapeHtml(tag.name)}</option>`
    ).join('');

    if (tagFilter) {
        tagFilter.innerHTML = '<option value="">所有标签</option>' + options;
    }
    if (uploadTags) {
        // 上传区域的标签显示为徽章
        if (tags.length === 0) {
            uploadTags.innerHTML = '<div class="text-muted"><i class="bi bi-info-circle"></i> 暂无标签，请先创建标签</div>';
        } else {
            uploadTags.innerHTML = tags.map(tag => {
                const nameEscaped = escapeHtml(tag.name);
                const color = tag.color || '#007bff';
                return `
                <div class="upload-tag-badge" data-tag-id="${tag.id}" onclick="toggleTagSelection(${tag.id})">
                    <span class="tag-color" style="background-color: ${color}"></span>
                    <span class="tag-name-text" style="color: ${color};">${nameEscaped}</span>
                </div>
                `;
            }).join('');
        }
    }
}

// 显示添加标签模态框
function showAddTagModal() {
    document.getElementById('addTagForm').reset();
    document.getElementById('tagColor').value = '#007bff';
    showModal('addTagModal');
}

// 添加标签
async function addTag() {
    const name = document.getElementById('tagName').value;
    const color = document.getElementById('tagColor').value || null;

    try {
        const response = await apiRequest(`${API_BASE_URL}/tags`, {
            method: 'POST',
            body: JSON.stringify({
                name,
                color
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('添加成功', 'success');
            // 延迟关闭模态框，确保提示能够显示
            setTimeout(() => {
                hideModal('addTagModal');
                loadTags();
            }, 800);
        } else {
            // 失败时显示提示，但保持弹窗打开
            showAlert('添加失败：' + (data.msg || '未知错误'), 'danger');
        }
    } catch (error) {
        // 网络错误时也显示提示，保持弹窗打开
        showAlert('添加失败：网络错误 - ' + error.message, 'danger');
    }
}

// 显示编辑标签模态框
function showEditTagModal(id, name, color) {
    document.getElementById('editTagId').value = id;
    document.getElementById('editTagName').value = name;
    document.getElementById('editTagColor').value = color || '#007bff';

    showModal('editTagModal');
}

// 更新标签
async function updateTag() {
    const id = document.getElementById('editTagId').value;
    const name = document.getElementById('editTagName').value;
    const color = document.getElementById('editTagColor').value || null;

    if (!name.trim()) {
        showAlert('标签名称不能为空', 'warning');
        return;
    }

    try {
        const response = await apiRequest(`${API_BASE_URL}/tags/${id}`, {
            method: 'PATCH',
            body: JSON.stringify({
                name: name.trim(),
                color: color || null
            })
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('修改成功', 'success');
            // 延迟关闭模态框，确保提示能够显示
            setTimeout(() => {
                hideModal('editTagModal');
                loadTags();
            }, 800);
        } else {
            // 失败时显示提示，但保持弹窗打开
            showAlert('修改失败：' + (data.msg || '未知错误'), 'danger');
        }
    } catch (error) {
        // 网络错误时也显示提示，保持弹窗打开
        showAlert('修改失败：网络错误 - ' + error.message, 'danger');
    }
}

// 显示删除标签确认模态框
function showDeleteTagModal(id, name) {
    document.getElementById('deleteConfirmMessage').innerHTML =
        `确定要删除标签 <strong>"${escapeHtml(name)}"</strong> 吗？<br><small class="text-muted">此操作不可撤销。</small>`;

    const confirmBtn = document.getElementById('confirmDeleteBtn');
    const modalElement = document.getElementById('deleteConfirmModal');
    
    // 移除之前的事件监听器
    const newConfirmBtn = confirmBtn.cloneNode(true);
    confirmBtn.parentNode.replaceChild(newConfirmBtn, confirmBtn);
    
    newConfirmBtn.addEventListener('click', async function() {
        await deleteTag(id, modalElement);
    });

    showModal('deleteConfirmModal');
}

// 删除标签
async function deleteTag(id, modalElement = null) {
    try {
        const response = await apiRequest(`${API_BASE_URL}/tags/${id}`, {
            method: 'DELETE'
        });

        const data = await response.json();

        if (response.ok && data.code === 0) {
            showAlert('标签已删除', 'success');
            // 操作成功后关闭弹窗
            if (modalElement) {
                hideModal(modalElement);
            }
            loadTags();
        } else {
            showAlert(data.msg || '删除失败', 'danger');
        }
    } catch (error) {
        showAlert('网络错误：' + error.message, 'danger');
    }
}

// ========== 工具函数 ==========

// 显示提示消息
function showAlert(message, type = 'info') {
    // 移除现有的提示
    const existingAlert = document.querySelector('.alert-toast');
    if (existingAlert) {
        existingAlert.remove();
    }

    // 创建新的提示
    const alertEl = document.createElement('div');
    alertEl.className = `alert alert-${type} alert-dismissible fade show alert-toast`;
    alertEl.innerHTML = `
        <span class="alert-message">${message}</span>
        <button type="button" class="btn-close alert-close-btn" aria-label="关闭"></button>
    `;

    document.body.appendChild(alertEl);
    
    // 为关闭按钮添加点击事件
    const closeBtn = alertEl.querySelector('.alert-close-btn');
    if (closeBtn) {
        closeBtn.addEventListener('click', function(e) {
            e.preventDefault();
            e.stopPropagation();
            alertEl.remove();
        });
    }

    // 3秒后自动移除
    setTimeout(() => {
        if (alertEl.parentNode) {
            alertEl.classList.remove('show');
            setTimeout(() => {
                if (alertEl.parentNode) {
                    alertEl.remove();
                }
            }, 300);
        }
    }, 3000);
}

// 格式化文件大小
function formatFileSize(bytes) {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return Math.round(bytes / Math.pow(k, i) * 100) / 100 + ' ' + sizes[i];
}

// 获取文件图标
function getFileIcon(extension) {
    const iconMap = {
        'pdf': 'bi-file-pdf',
        'doc': 'bi-file-word',
        'docx': 'bi-file-word',
        'xls': 'bi-file-excel',
        'xlsx': 'bi-file-excel',
        'ppt': 'bi-file-ppt',
        'pptx': 'bi-file-ppt',
        'zip': 'bi-file-zip',
        'rar': 'bi-file-zip',
        'jpg': 'bi-file-image',
        'jpeg': 'bi-file-image',
        'png': 'bi-file-image',
        'gif': 'bi-file-image',
        'mp4': 'bi-file-play',
        'mp3': 'bi-file-music',
        'txt': 'bi-file-text',
        'html': 'bi-file-code',
        'css': 'bi-file-code',
        'js': 'bi-file-code'
    };
    return iconMap[extension.toLowerCase()] || 'bi-file';
}

/**
 * HTML转义 - 防止XSS攻击
 * @param {string} text - 要转义的文本
 * @returns {string} 转义后的HTML
 */
function escapeHtml(text) {
    if (typeof text !== 'string') return '';
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

/**
 * 防抖函数 - 延迟执行，在指定时间内只执行最后一次
 * @param {Function} func - 要执行的函数
 * @param {number} wait - 等待时间（毫秒）
 * @returns {Function} 防抖后的函数
 */
function debounce(func, wait = 300) {
    let timeout;
    return function executedFunction(...args) {
        const later = () => {
            clearTimeout(timeout);
            func(...args);
        };
        clearTimeout(timeout);
        timeout = setTimeout(later, wait);
    };
}

/**
 * 节流函数 - 限制执行频率，在指定时间内最多执行一次
 * @param {Function} func - 要执行的函数
 * @param {number} limit - 时间限制（毫秒）
 * @returns {Function} 节流后的函数
 */
function throttle(func, limit = 300) {
    let inThrottle;
    return function executedFunction(...args) {
        if (!inThrottle) {
            func.apply(this, args);
            inThrottle = true;
            setTimeout(() => inThrottle = false, limit);
        }
    };
}

// 根据字符串生成颜色（用于分类）
function generateColorFromString(str) {
    let hash = 0;
    for (let i = 0; i < str.length; i++) {
        hash = str.charCodeAt(i) + ((hash << 5) - hash);
    }
    const hue = Math.abs(hash % 360);
    return `hsl(${hue}, 70%, 50%)`;
}

// 切换分类选中状态
function toggleCategorySelection(categoryId) {
    const badge = document.querySelector(`.upload-category-badge[data-category-id="${categoryId}"]`);
    if (badge) {
        badge.classList.toggle('selected');
    }
}

// 切换标签选中状态
function toggleTagSelection(tagId) {
    const badge = document.querySelector(`.upload-tag-badge[data-tag-id="${tagId}"]`);
    if (badge) {
        badge.classList.toggle('selected');
    }
}

// 获取选中的分类ID列表
function getSelectedCategoryIds() {
    const selectedBadges = document.querySelectorAll('.upload-category-badge.selected');
    return Array.from(selectedBadges).map(badge => parseInt(badge.getAttribute('data-category-id')));
}

// 获取选中的标签ID列表
function getSelectedTagIds() {
    const selectedBadges = document.querySelectorAll('.upload-tag-badge.selected');
    return Array.from(selectedBadges).map(badge => parseInt(badge.getAttribute('data-tag-id')));
}

// 根据字符串生成颜色（用于分类）
function generateColorFromString(str) {
    let hash = 0;
    for (let i = 0; i < str.length; i++) {
        hash = str.charCodeAt(i) + ((hash << 5) - hash);
    }
    const hue = Math.abs(hash % 360);
    return `hsl(${hue}, 70%, 50%)`;
}

// ============================================
// 展示页面 JavaScript - 绚烂交互效果
// ============================================

// 获取认证 token
function getAuthToken() {
    return localStorage.getItem('accessToken') || localStorage.getItem('token');
}

// API 请求封装（需要认证）
// 公开 API 请求封装（不需要认证）
async function publicApiRequest(url, options = {}) {
    const fullUrl = `${API_BASE_URL}${url}`;
    console.log('发送API请求:', fullUrl);

    const defaultOptions = {
        headers: {
            'Content-Type': 'application/json',
        },
    };

    try {
        const response = await fetch(fullUrl, {
            ...defaultOptions,
            ...options,
            headers: {
                ...defaultOptions.headers,
                ...options.headers,
            },
        });

        console.log('API响应状态:', response.status, response.statusText);

        if (!response.ok) {
            const errorText = await response.text();
            console.error('API请求失败:', response.status, errorText);
            throw new Error(`API request failed: ${response.status} ${response.statusText} - ${errorText}`);
        }

        const data = await response.json();
        console.log('API响应数据:', data);
        return data.data || data;
    } catch (error) {
        console.error('网络请求错误:', error);
        throw error;
    }
}

// ========== 分类展示页面 ==========

async function initCategoriesShow() {
    try {
        console.log('开始加载分类数据...');
        const categories = await publicApiRequest('/public/categories/with-stats');
        console.log('分类数据加载成功:', categories);

        document.getElementById('loadingState').style.display = 'none';

        if (!categories || categories.length === 0) {
            console.log('没有分类数据');
            document.getElementById('emptyState').style.display = 'block';
            return;
        }

        document.getElementById('categoriesGrid').style.display = 'grid';
        renderCategories(categories);
    } catch (error) {
        console.error('加载分类失败:', error);
        document.getElementById('loadingState').style.display = 'none';
        document.getElementById('emptyState').style.display = 'block';
        // 显示错误信息
        const emptyState = document.getElementById('emptyState');
        if (emptyState) {
            const errorText = emptyState.querySelector('.empty-text');
            if (errorText) {
                errorText.textContent = `加载失败: ${error.message}`;
            }
        }
    }
}

function renderCategories(categories) {
    const grid = document.getElementById('categoriesGrid');
    grid.innerHTML = '';

    categories.forEach((category, index) => {
        const card = createCategoryCard(category, index);
        grid.appendChild(card);
    });
}

function createCategoryCard(category, index) {
    const card = document.createElement('div');
    card.className = 'category-card';
    card.style.animationDelay = `${index * 0.1}s`;

    // 根据索引选择不同的渐变
    const gradients = [
        'linear-gradient(135deg, #667eea 0%, #764ba2 100%)',
        'linear-gradient(135deg, #f093fb 0%, #f5576c 100%)',
        'linear-gradient(135deg, #4facfe 0%, #00f2fe 100%)',
        'linear-gradient(135deg, #43e97b 0%, #38f9d7 100%)',
        'linear-gradient(135deg, #fa709a 0%, #fee140 100%)',
        'linear-gradient(135deg, #30cfd0 0%, #330867 100%)',
    ];
    const gradient = gradients[index % gradients.length];

    card.innerHTML = `
        <div class="category-icon">
            <i class="bi bi-folder-fill"></i>
        </div>
        <h3 class="category-name">${escapeHtml(category.name)}</h3>
        <p class="category-description">${category.description || '暂无描述'}</p>
        <div class="category-stats">
            <div class="stat-item">
                <i class="bi bi-play-circle-fill stat-icon video"></i>
                <span class="stat-value">${category.video_count || 0}</span>
                <span class="stat-label">视频</span>
            </div>
            <div class="stat-item">
                <i class="bi bi-image-fill stat-icon image"></i>
                <span class="stat-value">${category.image_count || 0}</span>
                <span class="stat-label">图片</span>
            </div>
            <div class="stat-item">
                <i class="bi bi-file-earmark-fill stat-icon other"></i>
                <span class="stat-value">${category.other_count || 0}</span>
                <span class="stat-label">其他</span>
            </div>
            <div class="stat-total">
                <span class="stat-value">${category.total_count || 0}</span>
                <span class="stat-label">总计</span>
            </div>
        </div>
    `;

    // 添加点击事件
    card.addEventListener('click', () => {
        showCategoryDetail(category);
    });

    // 添加悬停效果
    card.addEventListener('mouseenter', () => {
        card.style.borderColor = `rgba(102, 126, 234, 0.5)`;
    });

    card.addEventListener('mouseleave', () => {
        card.style.borderColor = `rgba(255, 255, 255, 0.1)`;
    });

    return card;
}

function showCategoryDetail(category) {
    const modal = new bootstrap.Modal(document.getElementById('categoryDetailModal'));
    const content = document.getElementById('categoryDetailContent');

    content.innerHTML = `
        <div class="row">
            <div class="col-md-6">
                <h5><i class="bi bi-info-circle"></i> 基本信息</h5>
                <p><strong>名称：</strong>${escapeHtml(category.name)}</p>
                <p><strong>描述：</strong>${category.description || '暂无描述'}</p>
                <p><strong>创建时间：</strong>${formatDate(category.created_at)}</p>
                <p><strong>更新时间：</strong>${formatDate(category.updated_at)}</p>
            </div>
            <div class="col-md-6">
                <h5><i class="bi bi-bar-chart-fill"></i> 文件统计</h5>
                <div class="category-stats">
                    <div class="stat-item">
                        <i class="bi bi-play-circle-fill stat-icon video"></i>
                        <span class="stat-value">${category.video_count || 0}</span>
                        <span class="stat-label">视频</span>
                    </div>
                    <div class="stat-item">
                        <i class="bi bi-image-fill stat-icon image"></i>
                        <span class="stat-value">${category.image_count || 0}</span>
                        <span class="stat-label">图片</span>
                    </div>
                    <div class="stat-item">
                        <i class="bi bi-file-earmark-fill stat-icon other"></i>
                        <span class="stat-value">${category.other_count || 0}</span>
                        <span class="stat-label">其他</span>
                    </div>
                    <div class="stat-total">
                        <span class="stat-value">${category.total_count || 0}</span>
                        <span class="stat-label">总计</span>
                    </div>
                </div>
            </div>
        </div>
    `;

    modal.show();
}

// ========== 标签展示页面 ==========

async function initTagsShow() {
    try {
        console.log('开始加载标签数据...');
        const tags = await publicApiRequest('/public/tags/with-stats');
        console.log('标签数据加载成功:', tags);

        document.getElementById('loadingState').style.display = 'none';

        if (!tags || tags.length === 0) {
            console.log('没有标签数据');
            document.getElementById('emptyState').style.display = 'block';
            return;
        }

        document.getElementById('tagsCloud').style.display = 'flex';
        renderTags(tags);
    } catch (error) {
        console.error('加载标签失败:', error);
        document.getElementById('loadingState').style.display = 'none';
        document.getElementById('emptyState').style.display = 'block';
        // 显示错误信息
        const emptyState = document.getElementById('emptyState');
        if (emptyState) {
            const errorText = emptyState.querySelector('.empty-text');
            if (errorText) {
                errorText.textContent = `加载失败: ${error.message}`;
            }
        }
    }
}

// 将函数暴露到全局作用域
window.initTagsShow = initTagsShow;

function renderTags(tags) {
    const cloud = document.getElementById('tagsCloud');
    cloud.innerHTML = '';

    if (!tags || tags.length === 0) {
        return;
    }

    // 找到最大和最小的文件数量，用于计算标签大小
    const counts = tags.map(tag => tag.total_count || 0);
    const maxCount = Math.max(...counts);
    const minCount = Math.min(...counts);
    const range = maxCount - minCount || 1; // 避免除以0

    // 打乱标签顺序，实现随机分布效果
    const shuffledTags = [...tags].sort(() => Math.random() - 0.5);

    shuffledTags.forEach((tag, index) => {
        const tagItem = createTagCloudItem(tag, index, maxCount, minCount, range);
        cloud.appendChild(tagItem);
    });
}

function createTagCloudItem(tag, index, maxCount, minCount, range) {
    const tagItem = document.createElement('a');
    tagItem.className = 'tag-cloud-item';
    tagItem.style.animationDelay = `${index * 0.05}s`;

    // 根据文件数量计算标签大小
    const count = tag.total_count || 0;
    const normalizedCount = range > 0 ? (count - minCount) / range : 0; // 0 到 1 之间的值

    // 根据 normalizedCount 分配大小级别
    let sizeClass = 'size-xs';
    if (normalizedCount >= 0.9) {
        sizeClass = 'size-xxxl';
    } else if (normalizedCount >= 0.75) {
        sizeClass = 'size-xxl';
    } else if (normalizedCount >= 0.6) {
        sizeClass = 'size-xl';
    } else if (normalizedCount >= 0.4) {
        sizeClass = 'size-lg';
    } else if (normalizedCount >= 0.2) {
        sizeClass = 'size-md';
    } else if (normalizedCount > 0) {
        sizeClass = 'size-sm';
    }

    tagItem.classList.add(sizeClass);

    // 使用标签颜色或默认颜色
    const tagColor = tag.color || '#667eea';
    const defaultColors = [
        '#667eea', '#764ba2', '#f093fb', '#f5576c',
        '#4facfe', '#00f2fe', '#43e97b', '#38f9d7',
        '#fa709a', '#fee140', '#30cfd0', '#330867'
    ];
    const bgColor = tag.color || defaultColors[index % defaultColors.length];

    // 设置背景色和边框色
    tagItem.style.background = `linear-gradient(135deg, ${bgColor}40, ${bgColor}20)`;
    tagItem.style.borderColor = `${bgColor}60`;
    tagItem.style.color = '#fff';

    // 设置随机旋转角度（-15度到15度之间）
    const rotation = (Math.random() - 0.5) * 30;
    tagItem.style.transform = `rotate(${rotation}deg)`;

    // 设置内容
    tagItem.innerHTML = `
        <span class="tag-name">${escapeHtml(tag.name)}</span>
        <span class="tag-count">(${count})</span>
    `;

    // 添加点击事件 - 跳转到文件展示页面
    tagItem.addEventListener('click', (e) => {
        e.preventDefault();
        window.location.href = `tag-files.html?tag_id=${tag.id}`;
    });

    // 添加悬停效果
    tagItem.addEventListener('mouseenter', function() {
        this.style.transform = `rotate(0deg) translateY(-5px) scale(1.15)`;
        this.style.background = `linear-gradient(135deg, ${bgColor}80, ${bgColor}60)`;
        this.style.borderColor = bgColor;
        this.style.zIndex = '100';
    });

    tagItem.addEventListener('mouseleave', function() {
        this.style.transform = `rotate(${rotation}deg)`;
        this.style.background = `linear-gradient(135deg, ${bgColor}40, ${bgColor}20)`;
        this.style.borderColor = `${bgColor}60`;
        this.style.zIndex = '1';
    });

    // 添加提示信息
    tagItem.title = `${tag.name}\n视频: ${tag.video_count || 0}\n图片: ${tag.image_count || 0}\n其他: ${tag.other_count || 0}\n总计: ${count}`;

    return tagItem;
}

function showTagDetail(tag) {
    const modal = new bootstrap.Modal(document.getElementById('tagDetailModal'));
    const content = document.getElementById('tagDetailContent');

    const tagColor = tag.color || '#667eea';

    content.innerHTML = `
        <div class="row">
            <div class="col-md-6">
                <h5><i class="bi bi-info-circle"></i> 基本信息</h5>
                <p><strong>名称：</strong>${escapeHtml(tag.name)}</p>
                <p><strong>颜色：</strong>
                    ${tag.color ? `<span class="tag-color-badge" style="background-color: ${tag.color}; display: inline-block; vertical-align: middle; margin-left: 10px;"></span>` : '默认颜色'}
                </p>
                <p><strong>创建时间：</strong>${formatDate(tag.created_at)}</p>
            </div>
            <div class="col-md-6">
                <h5><i class="bi bi-bar-chart-fill"></i> 文件统计</h5>
                <div class="tag-stats">
                    <div class="stat-item">
                        <i class="bi bi-play-circle-fill stat-icon video"></i>
                        <span class="stat-value">${tag.video_count || 0}</span>
                        <span class="stat-label">视频</span>
                    </div>
                    <div class="stat-item">
                        <i class="bi bi-image-fill stat-icon image"></i>
                        <span class="stat-value">${tag.image_count || 0}</span>
                        <span class="stat-label">图片</span>
                    </div>
                    <div class="stat-item">
                        <i class="bi bi-file-earmark-fill stat-icon other"></i>
                        <span class="stat-value">${tag.other_count || 0}</span>
                        <span class="stat-label">其他</span>
                    </div>
                    <div class="stat-total">
                        <span class="stat-value">${tag.total_count || 0}</span>
                        <span class="stat-label">总计</span>
                    </div>
                </div>
            </div>
        </div>
    `;

    modal.show();
}

// ========== 工具函数 ==========


function formatDate(dateString) {
    if (!dateString) return '未知';
    const date = new Date(dateString);
    return date.toLocaleString('zh-CN', {
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
    });
}

function adjustBrightness(color, percent) {
    // 简单的亮度调整函数
    const num = parseInt(color.replace('#', ''), 16);
    const r = Math.max(0, Math.min(255, (num >> 16) + percent));
    const g = Math.max(0, Math.min(255, ((num >> 8) & 0x00FF) + percent));
    const b = Math.max(0, Math.min(255, (num & 0x0000FF) + percent));
    return '#' + ((r << 16) | (g << 8) | b).toString(16).padStart(6, '0');
}

// ============================================
// 展示页面和索引页面合并的JavaScript
// ============================================

// Index页面初始化函数
async function initIndexPage() {
    try {
        console.log('初始化Index页面...');

        // 加载分类列表（用于筛选器）
        await loadCategoriesForFilter();

        // 加载统计数据
        await loadFileStats();

        // 应用筛选并显示文件列表
        applyFilters();

        console.log('Index页面初始化完成');
    } catch (error) {
        console.error('Index页面初始化失败:', error);
    }
}

// 加载文件统计数据
async function loadFileStats() {
    try {
        console.log('开始加载文件统计数据...');
        const stats = await publicApiRequest('/public/stats');
        const statsSection = document.getElementById('statsSection');

        if (!statsSection) {
            console.warn('statsSection 元素不存在，跳过统计数据加载');
            return;
        }

        console.log('统计数据:', stats);

        if (stats && stats.overall) {
            // 更新整体统计数据
            document.getElementById('totalFilesCount').textContent = formatNumber(stats.overall.total_files);
            document.getElementById('videoFilesCount').textContent = formatNumber(stats.overall.video_files);
            document.getElementById('imageFilesCount').textContent = formatNumber(stats.overall.image_files);
            document.getElementById('otherFilesCount').textContent = formatNumber(stats.overall.other_files);
            document.getElementById('totalSizeDisplay').textContent = formatFileSize(stats.overall.total_size);

            // 如果有分类统计数据，显示分类详情
            if (stats.by_category && stats.by_category.length > 0) {
                displayCategoryStats(stats.by_category);
            }

            // 显示统计区域
            statsSection.style.display = 'block';

            console.log('文件统计数据加载完成');
        } else {
            console.warn('统计数据格式不正确');
        }
    } catch (error) {
        console.error('加载统计数据失败:', error);
        // 不抛出错误，让初始化继续
    }
}

// 显示分类统计详情
function displayCategoryStats(categoryStats) {
    const categoryStatsList = document.getElementById('categoryStatsList');
    if (!categoryStatsList) return;

    const html = categoryStats.map(category => `
        <div class="category-stat-item">
            <div class="category-stat-header">
                <span class="category-name">${category.category_name}</span>
                <span class="category-total">${formatNumber(category.total_files)} 个文件</span>
            </div>
            <div class="category-stat-details">
                <div class="stat-detail-item">
                    <i class="bi bi-camera-video"></i>
                    <span>视频: ${formatNumber(category.video_files)}</span>
                </div>
                <div class="stat-detail-item">
                    <i class="bi bi-images"></i>
                    <span>图片: ${formatNumber(category.image_files)}</span>
                </div>
                <div class="stat-detail-item">
                    <i class="bi bi-file-earmark"></i>
                    <span>其他: ${formatNumber(category.other_files)}</span>
                </div>
                <div class="stat-detail-item">
                    <i class="bi bi-hdd"></i>
                    <span>大小: ${formatFileSize(category.total_size)}</span>
                </div>
            </div>
        </div>
    `).join('');

    categoryStatsList.innerHTML = html;
}

// 格式化数字显示
function formatNumber(num) {
    if (num >= 1000000) {
        return (num / 1000000).toFixed(1) + 'M';
    } else if (num >= 1000) {
        return (num / 1000).toFixed(1) + 'K';
    }
    return num.toString();
}

// 格式化文件大小显示
function formatFileSize(bytes) {
    if (bytes === 0) return '0 B';

    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));

    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
}

// 切换统计详情显示
function toggleStatsDetail() {
    const statsDetail = document.getElementById('statsDetail');
    const toggleBtn = document.querySelector('.btn-stats-toggle');
    const toggleIcon = toggleBtn.querySelector('.bi');
    const toggleText = toggleBtn.querySelector('span');

    if (statsDetail.style.display === 'none') {
        statsDetail.style.display = 'block';
        toggleIcon.className = 'bi bi-chevron-up';
        toggleText.textContent = '收起详情';
    } else {
        statsDetail.style.display = 'none';
        toggleIcon.className = 'bi bi-chevron-down';
        toggleText.textContent = '展开详情';
    }
}

// 加载分类列表
async function loadCategoriesForFilter() {
    try {
        console.log('开始加载分类列表（用于筛选器）...');
        const categories = await publicApiRequest('/public/categories/with-stats');
        const categorySelect = document.getElementById('categoryFilter');

        if (!categorySelect) {
            console.warn('categoryFilter 元素不存在，跳过分类加载');
            return;
        }

        console.log('分类数据:', categories);

        // 清空现有选项（保留"全部分类"）
        categorySelect.innerHTML = '<option value="">全部分类</option>';

        // 添加分类选项
        if (categories && Array.isArray(categories)) {
            categories.forEach(category => {
                const option = document.createElement('option');
                option.value = category.id;
                option.textContent = `${category.name} (${category.total_count || 0})`;
                categorySelect.appendChild(option);
            });
        }

        console.log('分类列表（用于筛选器）加载完成');
    } catch (error) {
        console.error('加载分类失败:', error);
        // 不抛出错误，让初始化继续
    }
}

// 应用筛选
async function applyFilters() {
    // 更新筛选条件，安全地获取元素值
    const categoryFilter = document.getElementById('categoryFilter');
    const albumFilter = document.getElementById('albumFilter');
    const subjectFilter = document.getElementById('subjectFilter');
    const fileTypeFilter = document.getElementById('fileTypeFilter');
    const sizeFilter = document.getElementById('sizeFilter');
    const timeFilter = document.getElementById('timeFilter');
    const sortFilter = document.getElementById('sortFilter');

    indexCurrentFilters.category_id = categoryFilter ? categoryFilter.value : '';
    indexCurrentFilters.album = albumFilter ? albumFilter.value : '';
    indexCurrentFilters.subject = subjectFilter ? subjectFilter.value : '';
    indexCurrentFilters.file_type = fileTypeFilter ? fileTypeFilter.value : '';
    indexCurrentFilters.size = sizeFilter ? sizeFilter.value : '';
    indexCurrentFilters.time = timeFilter ? timeFilter.value : '';
    indexCurrentFilters.sort = sortFilter ? sortFilter.value : 'time_desc';

    console.log('=== 筛选开始 ===');
    console.log('当前筛选条件:', indexCurrentFilters);

    console.log('=== 开始加载筛选数据 ===');

    // 获取所有符合筛选条件的数据
    const result = await loadFilteredFiles();
    indexFilteredFiles = result.files;

    console.log('=== 数据加载完成 ===');
    console.log('筛选后filteredFiles长度:', indexFilteredFiles ? indexFilteredFiles.length : 0);

    if (indexFilteredFiles && indexFilteredFiles.length > 0) {
        console.log('筛选后的前10个文件名:');
        indexFilteredFiles.slice(0, 10).forEach((f, i) => console.log(`  ${i+1}. ${f.name || '未知文件名'}`));
    } else {
        console.warn('没有筛选到任何文件');
    }
    console.log('=== 筛选结束 ===');

    // 更新筛选选项
    updateFilterOptions(result.options);

    // 重置到第一页
    indexCurrentPage = 1;

    // 数据加载完成后，再进行排序和显示
    console.log('=== 开始显示文件（含排序）===');

    // 确保异步操作完成后执行排序
    setTimeout(() => {
        displayFilteredFiles();
    }, 100);

    // 筛选后重新布局
    setTimeout(() => {
        try {
            if (indexMasonryInstance) {
                console.log('筛选后重新布局 Masonry');
                relayoutIndexMasonry();
            } else {
                // 使用CSS Grid后备布局
                const container = document.getElementById('grid');
                if (container) {
                    applyCSSGridLayout(container, indexCurrentFilters.layout);
                }
            }
        } catch (error) {
            console.error('布局重新失败:', error);
            // 使用CSS Grid后备布局
            const container = document.getElementById('grid');
            if (container) {
                applyCSSGridLayout(container, indexCurrentFilters.layout);
            }
        }
    }, 200);
}

// 获取筛选后的文件数据
async function loadFilteredFiles() {
    if (indexIsLoading) return [];

    try {
        indexIsLoading = true;
        console.log('开始获取筛选后的完整数据...');

        // 获取所有符合当前筛选条件的数据
        let allFilteredData = [];
        let page = 1;
        const maxPages = 1000; // 最多加载1000页

        while (page <= maxPages) {
            const params = new URLSearchParams();
            params.append('page', page);
            params.append('page_size', 1000);

            // 添加筛选参数（只添加服务器端能处理的筛选）
            if (indexCurrentFilters.category_id) {
                params.append('category_id', indexCurrentFilters.category_id);
            }

            console.log(`第${page}页请求参数:`, params.toString());

            const response = await publicApiRequest(`/public/files?${params.toString()}`);

            let files = [];
            if (response && response.files) {
                files = response.files;
            } else if (Array.isArray(response)) {
                files = response;
            }

            if (files.length === 0) {
                break; // 没有更多数据了
            }

            allFilteredData = allFilteredData.concat(files);

            // 如果返回的数据少于page_size，说明已经是最后一页
            if (files.length < 100) {
                break;
            }

            page++;
        }

        console.log(`获取到 ${allFilteredData.length} 个基础筛选数据`);

        // 在客户端进行额外的筛选（Album、Subject、文件类型、大小、时间）
        let filteredData = [...allFilteredData];

        // 文件类型筛选
        if (indexCurrentFilters.file_type) {
            filteredData = filteredData.filter(file => {
                if (indexCurrentFilters.file_type === 'image') {
                    return isImageFile(file);
                } else if (indexCurrentFilters.file_type === 'video') {
                    return isVideoFile(file);
                } else if (indexCurrentFilters.file_type === 'other') {
                    return !isImageFile(file) && !isVideoFile(file);
                }
                return true;
            });
            console.log(`文件类型筛选后剩余 ${filteredData.length} 个数据`);
        }

        // Album筛选
        if (indexCurrentFilters.album) {
            filteredData = filteredData.filter(file => {
                const extraInfo = getExtraInfo(file);
                if (!extraInfo) return false;

                let album = '';
                if (extraInfo.uploaders && Array.isArray(extraInfo.uploaders) && extraInfo.uploaders.length > 0) {
                    const uploader = extraInfo.uploaders[0];
                    album = uploader.album || '';
                } else {
                    album = extraInfo.album || '';
                }

                return album.trim() === indexCurrentFilters.album.trim();
            });
            console.log(`Album筛选后剩余 ${filteredData.length} 个数据`);
        }

        // Subject筛选
        if (indexCurrentFilters.subject) {
            filteredData = filteredData.filter(file => {
                const extraInfo = getExtraInfo(file);
                if (!extraInfo) return false;

                let subject = '';
                if (extraInfo.uploaders && Array.isArray(extraInfo.uploaders) && extraInfo.uploaders.length > 0) {
                    const uploader = extraInfo.uploaders[0];
                    subject = uploader.subject || '';
                } else {
                    subject = extraInfo.subject || '';
                }

                return subject.trim() === indexCurrentFilters.subject.trim();
            });
            console.log(`Subject筛选后剩余 ${filteredData.length} 个数据`);
        }

        // 大小筛选
        if (indexCurrentFilters.size) {
            filteredData = filteredData.filter(file => {
                const size = file.size;
                switch (indexCurrentFilters.size) {
                    case '0-1MB':
                        return size < 1024 * 1024;
                    case '1MB-10MB':
                        return size >= 1024 * 1024 && size < 10 * 1024 * 1024;
                    case '10MB-100MB':
                        return size >= 10 * 1024 * 1024 && size < 100 * 1024 * 1024;
                    case '100MB-1GB':
                        return size >= 100 * 1024 * 1024 && size < 1024 * 1024 * 1024;
                    case '1GB+':
                        return size >= 1024 * 1024 * 1024;
                    default:
                        return true;
                }
            });
            console.log(`大小筛选后剩余 ${filteredData.length} 个数据`);
        }

        // 时间筛选
        if (indexCurrentFilters.time) {
            const now = new Date();
            let timeThreshold = new Date();

            switch (indexCurrentFilters.time) {
                case 'today':
                    timeThreshold.setHours(0, 0, 0, 0);
                    break;
                case 'week':
                    timeThreshold.setDate(now.getDate() - 7);
                    break;
                case 'month':
                    timeThreshold.setMonth(now.getMonth() - 1);
                    break;
                case 'year':
                    timeThreshold.setFullYear(now.getFullYear() - 1);
                    break;
            }

            filteredData = filteredData.filter(file => {
                const fileDate = new Date(file.created_at);
                return fileDate >= timeThreshold;
            });
            console.log(`时间筛选后剩余 ${filteredData.length} 个数据`);
        }

        console.log(`客户端筛选完成后总共 ${filteredData.length} 个数据`);

        // 生成筛选选项信息
        const filterOptions = generateFilterOptions(filteredData);

        return {
            files: filteredData,
            options: filterOptions
        };

    } catch (error) {
        console.error('获取筛选数据失败:', error);
        return {
            files: [],
            options: { albums: [], subjects: [] }
        };
    } finally {
        indexIsLoading = false;
    }
}

// 生成筛选选项
function generateFilterOptions(files) {
    const albums = new Set();
    const subjects = new Set();

    files.forEach(file => {
        const extraInfo = getExtraInfo(file);
        if (extraInfo) {
            let album = '', subject = '';

            if (extraInfo.uploaders && Array.isArray(extraInfo.uploaders) && extraInfo.uploaders.length > 0) {
                const uploader = extraInfo.uploaders[0];
                album = uploader.album || '';
                subject = uploader.subject || '';
            } else {
                album = extraInfo.album || '';
                subject = extraInfo.subject || '';
            }

            if (album.trim()) albums.add(album.trim());
            if (subject.trim()) subjects.add(subject.trim());
        }
    });

    return {
        albums: Array.from(albums).sort(),
        subjects: Array.from(subjects).sort()
    };
}

// 更新筛选选项
function updateFilterOptions(options = null) {
    // 更新Album下拉选项
    const albumSelect = document.getElementById('albumFilter');
    const currentAlbum = albumSelect ? albumSelect.value : '';
    if (albumSelect) {
        albumSelect.innerHTML = '<option value="">全部Album</option>';
        if (options && options.albums) {
            options.albums.forEach(album => {
                const option = document.createElement('option');
                option.value = album;
                option.textContent = album;
                if (option.value === currentAlbum) {
                    option.selected = true;
                }
                albumSelect.appendChild(option);
            });
        }
    }

    // 更新Subject下拉选项
    const subjectSelect = document.getElementById('subjectFilter');
    const currentSubject = subjectSelect ? subjectSelect.value : '';
    if (subjectSelect) {
        subjectSelect.innerHTML = '<option value="">全部Subject</option>';
        if (options && options.subjects) {
            options.subjects.forEach(subject => {
                const option = document.createElement('option');
                option.value = subject;
                option.textContent = subject;
                if (option.value === currentSubject) {
                    option.selected = true;
                }
                subjectSelect.appendChild(option);
            });
        }
    }

    console.log('更新筛选选项完成');
}

// 显示筛选后的文件
function displayFilteredFiles() {
    const loadingState = document.getElementById('loadingState');
    if (loadingState) loadingState.style.display = 'none';

    const grid = document.getElementById('grid');
    if (grid) grid.style.display = 'none';

    const emptyState = document.getElementById('emptyState');
    if (emptyState) emptyState.style.display = 'none';

    const paginationContainer = document.getElementById('paginationContainer');
    if (paginationContainer) paginationContainer.style.display = 'none';

    console.log('displayFilteredFiles - filteredFiles长度:', indexFilteredFiles ? indexFilteredFiles.length : 0);

    if (!indexFilteredFiles || indexFilteredFiles.length === 0) {
        console.warn('没有筛选后的文件数据');
        if (emptyState) emptyState.style.display = 'block';
        const fileCountElement = document.getElementById('fileCount');
        if (fileCountElement) {
            fileCountElement.innerHTML = `
                <i class="bi bi-files"></i>
                <span>共 <strong>0</strong> 个文件</span>
            `;
        }
        return;
    }

    // 等待数据完全加载完成后进行排序
    console.log(`开始对 ${indexFilteredFiles.length} 个文件进行排序，当前排序方式: ${indexCurrentFilters.sort}`);

    // 确保数据已完全加载
    if (!indexFilteredFiles || indexFilteredFiles.length === 0) {
        console.warn('数据未加载完成，跳过排序');
        return;
    }

    // 对整个数据集进行排序
    const sortBy = indexCurrentFilters.sort || 'time_desc';
    console.log(`执行排序: ${sortBy}，数据长度: ${indexFilteredFiles.length}`);

    // 创建排序后的副本
    const sortedFiles = [...indexFilteredFiles];

    // 执行排序
    sortedFiles.sort((a, b) => {
        let result = 0;
        switch (sortBy) {
            case 'time_desc':
                result = new Date(b.created_at) - new Date(a.created_at);
                break;
            case 'time_asc':
                result = new Date(a.created_at) - new Date(b.created_at);
                break;
            case 'name_asc':
                result = sortByName(a, b, true);
                break;
            case 'name_desc':
                result = sortByName(a, b, false);
                break;
            case 'size_desc':
                result = b.size - a.size;
                break;
            case 'size_asc':
                result = a.size - b.size;
                break;
            case 'type':
                result = sortByType(a, b);
                break;
            default:
                result = new Date(b.created_at) - new Date(a.created_at);
        }
        return result;
    });

    console.log(`排序完成，排序后的前5个文件名:`);
    sortedFiles.slice(0, 5).forEach((f, i) => console.log(`  ${i+1}. ${f.name || '未知文件名'}`));

    // 验证排序结果
    if (sortedFiles.length > 1) {
        const firstFile = sortedFiles[0];
        const lastFile = sortedFiles[sortedFiles.length - 1];
        console.log(`排序验证 - 第一个文件: ${firstFile.name || '未知'} (${new Date(firstFile.created_at).toLocaleString()})`);
        console.log(`排序验证 - 最后一个文件: ${lastFile.name || '未知'} (${new Date(lastFile.created_at).toLocaleString()})`);
    }

    // 分页处理
    const total = sortedFiles.length;
    const totalPages = Math.ceil(total / indexPageSize);
    const startIndex = (indexCurrentPage - 1) * indexPageSize;
    const endIndex = Math.min(startIndex + indexPageSize, total);
    const pageFiles = sortedFiles.slice(startIndex, endIndex);

    console.log(`第 ${indexCurrentPage} 页显示 ${pageFiles.length} 个文件 (共 ${total} 个文件)`);

    // 更新文件计数
    const fileCountElement = document.getElementById('fileCount');
    if (fileCountElement) {
        fileCountElement.innerHTML = `
            <i class="bi bi-files"></i>
            <span>共 <strong>${total}</strong> 个文件</span>
        `;
    }

    // 隐藏加载状态
    if (loadingState) loadingState.style.display = 'none';

    if (emptyState) emptyState.style.display = 'none';

    // 渲染文件
    renderFiles(pageFiles);

    // 显示文件容器
    if (grid) {
        grid.style.display = 'block';
    }

    // 渲染分页
    renderPagination(total, indexCurrentPage, indexPageSize);
}

// 重置筛选
async function resetFilters() {
    document.getElementById('categoryFilter').value = '';
    document.getElementById('albumFilter').value = '';
    document.getElementById('subjectFilter').value = '';
    document.getElementById('fileTypeFilter').value = '';
    document.getElementById('sizeFilter').value = '';
    document.getElementById('timeFilter').value = '';
    document.getElementById('sortFilter').value = 'time_desc';

    indexCurrentFilters = {
        category_id: '',
        album: '',
        subject: '',
        file_type: '',
        size: '',
        time: '',
        search: '',
        sort: 'time_desc',
        layout: 'masonry'
    };

    console.log('重置筛选后，indexCurrentFilters:', indexCurrentFilters);

    // 重置布局
    onLayoutChange('masonry');

    // 应用筛选
    applyFilters();
}

// 渲染文件列表
function renderFiles(files) {
    const container = document.getElementById('grid');
    if (!container) {
        console.error('grid 元素不存在');
        return;
    }

    // 确保容器有正确的布局类
    const currentLayout = indexCurrentFilters.layout || 'masonry';
    container.className = `grid ${currentLayout}-layout`;

    // 清空容器
    container.innerHTML = '';

    if (!files || files.length === 0) {
        console.warn('renderFiles: 文件列表为空');
        return;
    }

    console.log('renderFiles: 开始渲染', files.length, '个文件');

    // 先添加所有文件项到容器
    files.forEach((file, index) => {
        try {
            const fileItem = createFileItem(file, index);
            if (fileItem) {
                container.appendChild(fileItem);
            } else {
                console.error('createFileItem 返回 null，文件ID:', file.id);
            }
        } catch (error) {
            console.error('创建文件项失败，文件ID:', file.id, error);
        }
    });

    console.log('renderFiles: 渲染完成，容器子元素数量:', container.children.length);

    // 延迟初始化 Masonry，确保 DOM 更新完成
    setTimeout(() => {
        try {
            initMasonry();

            // 添加渐进动画效果
            const fileItems = container.querySelectorAll('.grid-item');
            fileItems.forEach((item, index) => {
                setTimeout(() => {
                    item.classList.add('show');
                }, Math.min(index * 30, 300)); // 限制最大延迟时间
            });

        } catch (error) {
            console.error('布局初始化失败:', error);
        }
    }, 150);
}

// 优化的图片懒加载管理器
class LazyImageLoader {
    constructor() {
        this.observer = null;
        this.init();
    }

    init() {
        // 检查浏览器是否支持 Intersection Observer
        if ('IntersectionObserver' in window) {
            this.observer = new IntersectionObserver((entries) => {
                entries.forEach(entry => {
                    if (entry.isIntersecting) {
                        const img = entry.target;
                        this.loadImage(img);
                        this.observer.unobserve(img);
                    }
                });
            }, {
                rootMargin: '50px 0px', // 提前50px开始加载
                threshold: 0.01
            });
        }
    }

    observe(img) {
        if (this.observer) {
            this.observer.observe(img);
        } else {
            // 降级方案：直接加载
            this.loadImage(img);
        }
    }

    loadImage(img) {
        const file = JSON.parse(img.dataset.file || '{}');
        const hasThumbnail = file.thumbnail_uuid && file.thumbnail_uuid.trim() !== '';
        const originalUrl = img.dataset.original;

        if (hasThumbnail) {
            const thumbnailUrl = `${API_BASE_URL}/public/files/${file.id}/thumbnail`;
            this.fetchAndSetImage(img, thumbnailUrl, true);
        } else if (originalUrl) {
            this.fetchAndSetImage(img, originalUrl, false);
        } else {
            this.showErrorState(img);
        }
    }

    fetchAndSetImage(img, url, isThumbnail) {
        fetch(url)
            .then(response => {
                if (!response.ok) {
                    throw new Error(`HTTP ${response.status}`);
                }
                return response.blob();
            })
            .then(blob => {
                if (blob.size === 0) {
                    throw new Error('图片数据为空');
                }
                const blobUrl = URL.createObjectURL(blob);
                img.src = blobUrl;
                img.style.backgroundColor = 'transparent';

                // 清理内存：图片加载完成后释放blob URL
                img.onload = () => {
                    // 延迟清理，避免闪烁
                    setTimeout(() => {
                        if (img.src.startsWith('blob:')) {
                            URL.revokeObjectURL(img.src);
                        }
                    }, 1000);
                };
            })
            .catch(error => {
                console.warn('图片加载失败:', url, error);
                // 如果是缩略图加载失败，尝试加载原图
                if (isThumbnail && img.dataset.original && img.dataset.original !== url) {
                    this.fetchAndSetImage(img, img.dataset.original, false);
                } else {
                    this.showErrorState(img);
                }
            });
    }

    showErrorState(img) {
        img.style.opacity = '0.3';
        img.style.backgroundColor = 'rgba(245, 87, 108, 0.1)';
    }
}

// 创建全局懒加载实例
const lazyImageLoader = new LazyImageLoader();

// 创建文件卡片
function createFileItem(file, index) {
    const div = document.createElement('div');
    div.className = 'grid-item';

    const img = new Image();
    img.decoding = 'async';
    img.alt = file.name || '';
    img.style.cursor = 'pointer';
    img.title = '点击查看原图';
    img.style.backgroundColor = 'rgba(102, 126, 234, 0.1)';

    // 存储文件信息和URL
    img.dataset.file = JSON.stringify(file);
    img.dataset.original = `${API_BASE_URL}/public/files/download/${file.id}`;

    img.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        showFilePreview(file);
    }, { passive: false });

    // 使用优化的懒加载管理器
    lazyImageLoader.observe(img);

    // 错误处理
    img.onerror = () => {
        lazyImageLoader.showErrorState(img);
    };

    div.appendChild(img);
    return div;
}

// 判断是否是图片文件
function isImageFile(file) {
    const imageExtensions = ['jpg', 'jpeg', 'png', 'gif', 'bmp', 'webp', 'svg', 'ico'];
    const imageMimeTypes = ['image/jpeg', 'image/png', 'image/gif', 'image/bmp', 'image/webp', 'image/svg+xml', 'image/x-icon'];

    if (file.extension && imageExtensions.includes(file.extension.toLowerCase())) {
        return true;
    }
    if (file.mime_type && imageMimeTypes.some(mime => file.mime_type.toLowerCase().startsWith(mime))) {
        return true;
    }
    return false;
}

// 判断是否是视频文件
function isVideoFile(file) {
    const videoExtensions = ['mp4', 'avi', 'mov', 'wmv', 'flv', 'webm', 'mkv', 'm4v', '3gp'];
    const videoMimeTypes = ['video/mp4', 'video/avi', 'video/quicktime', 'video/x-msvideo', 'video/x-flv', 'video/webm', 'video/x-matroska'];

    if (file.extension && videoExtensions.includes(file.extension.toLowerCase())) {
        return true;
    }
    if (file.mime_type && videoMimeTypes.some(mime => file.mime_type.toLowerCase().startsWith(mime))) {
        return true;
    }
    return false;
}

// 格式化文件大小
function formatFileSize(bytes) {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return Math.round(bytes / Math.pow(k, i) * 100) / 100 + ' ' + sizes[i];
}

// 显示文件预览
function showFilePreview(file) {
    // 使用单例模态框实例，避免重复创建导致事件绑定丢失
    const modalElement = document.getElementById('filePreviewModal');
    if (!modalElement) {
        console.error('文件预览模态框元素不存在');
        return;
    }

    // 如果实例不存在，创建它
    if (!indexFilePreviewModalInstance) {
        if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
            indexFilePreviewModalInstance = new bootstrap.Modal(modalElement, {
                backdrop: true,
                keyboard: true,
                focus: true
            });
        } else {
            console.error('Bootstrap Modal 不可用');
            return;
        }
    }

    const content = document.getElementById('filePreviewContent');
    const title = document.getElementById('previewFileName');

    if (!content || !title) {
        console.error('文件预览模态框内容元素不存在');
        return;
    }

    title.textContent = file.name;

    const isImage = isImageFile(file);
    const isVideo = isVideoFile(file);

    // 使用公开API
    if (isImage) {
        const imageUrl = `${API_BASE_URL}/public/files/download/${file.id}`;
        const img = document.createElement('img');
        img.alt = escapeHtml(file.name);
        img.style.display = 'block';
        img.style.margin = '0 auto';
        img.style.maxWidth = '100%';
        img.style.maxHeight = 'calc(95vh - 8rem)';
        img.style.width = 'auto';
        img.style.height = 'auto';
        img.style.objectFit = 'contain';

        // 使用fetch加载图片
        fetch(imageUrl)
        .then(response => {
            if (!response.ok) {
                throw new Error(`HTTP ${response.status}: ${response.statusText}`);
            }
            return response.blob();
        })
        .then(blob => {
            const blobUrl = URL.createObjectURL(blob);
            img.src = blobUrl;
            img.onload = function() {
                adjustModalSize(img);
            };
        })
        .catch(error => {
            console.error('加载图片失败:', error);
            content.innerHTML = `
                <div class="file-icon-large">${getFileIcon(file)}</div>
                <p>文件名: ${escapeHtml(file.name)}</p>
                <p>大小: ${formatFileSize(file.size)}</p>
                <p>类型: ${file.mime_type || '未知'}</p>
                <p class="text-danger">加载失败: ${error.message}</p>
                <a href="${imageUrl}" class="btn btn-primary mt-3" download>
                    <i class="bi bi-download"></i> 下载文件
                </a>
            `;
            return;
        });

        // 创建图片容器，包含图片和信息
        const imageContainer = document.createElement('div');
        imageContainer.style.textAlign = 'center';

        // 添加图片
        imageContainer.appendChild(img);

        // 添加图片信息
        const infoDiv = document.createElement('div');
        infoDiv.style.marginTop = '1rem';
        infoDiv.style.padding = '1rem';
        infoDiv.style.background = 'rgba(0, 0, 0, 0.05)';
        infoDiv.style.borderRadius = '8px';
        infoDiv.style.fontSize = '0.9rem';
        infoDiv.innerHTML = `
            <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 0.5rem; margin-bottom: 0.5rem;">
                <div><strong>文件名:</strong> ${escapeHtml(file.name)}</div>
                <div><strong>大小:</strong> ${formatFileSize(file.size)}</div>
                <div><strong>类型:</strong> ${file.mime_type || '未知'}</div>
                <div><strong>上传时间:</strong> ${new Date(file.created_at).toLocaleString()}</div>
            </div>
            <div style="text-align: center;">
                <a href="${imageUrl}" class="btn btn-primary btn-sm" download>
                    <i class="bi bi-download"></i> 下载原图
                </a>
            </div>
        `;

        imageContainer.appendChild(infoDiv);
        content.innerHTML = '';
        content.appendChild(imageContainer);
    } else if (isVideo) {
        // 检查文件大小，超过1G的文件不进行前端播放
        const fileSizeGB = file.size / (1024 * 1024 * 1024); // 转换为GB
        const sizeLimitGB = 1;

        if (fileSizeGB > sizeLimitGB) {
            // 文件过大，显示提示信息
            console.log(`文件过大: ${formatFileSize(file.size)} (${fileSizeGB.toFixed(2)}GB)，不进行前端播放`);

            content.innerHTML = `
                <div class="text-center">
                    <div class="file-icon-large">${getFileIcon(file)}</div>
                    <h5 class="text-warning mb-3">
                        <i class="bi bi-exclamation-triangle-fill"></i>
                        文件过大
                    </h5>
                    <p><strong>文件大小:</strong> ${formatFileSize(file.size)} (${fileSizeGB.toFixed(2)}GB)</p>
                    <p class="text-muted mb-4">文件超过${sizeLimitGB}GB，建议进入后台管理系统进行查看</p>
                    <div class="alert alert-info">
                        <i class="bi bi-info-circle"></i>
                        <strong>提示：</strong>大文件播放可能严重影响浏览器性能，请使用后台管理系统进行文件管理操作。
                    </div>
                    <button type="button" class="btn btn-secondary mt-3" onclick="if(indexFilePreviewModalInstance) indexFilePreviewModalInstance.hide();">
                        <i class="bi bi-x-circle"></i> 关闭
                    </button>
                </div>
            `;

            // 显示模态框
            if (indexFilePreviewModalInstance) {
                indexFilePreviewModalInstance.show();
            }
            return;
        }

        // 文件大小正常，使用传统的下载播放方式
        console.log(`文件大小正常: ${formatFileSize(file.size)} (${fileSizeGB.toFixed(2)}GB)，进行前端播放`);

        const videoUrl = `${API_BASE_URL}/public/files/download/${file.id}`;
        const video = document.createElement('video');
        video.controls = true;
        video.style.display = 'block';
        video.style.margin = '0 auto';
        video.style.maxWidth = 'calc(95vw - 4rem)';
        video.style.maxHeight = 'calc(95vh - 8rem)';
        video.style.width = 'auto';
        video.style.height = 'auto';

        // 显示加载提示
        content.innerHTML = `
            <div class="text-center">
                <div class="spinner-border text-primary" role="status">
                    <span class="visually-hidden">加载中...</span>
                </div>
                <p class="mt-3">正在加载视频文件...</p>
                <p class="text-muted">文件大小: ${formatFileSize(file.size)}</p>
            </div>
        `;

        // 使用fetch加载视频
        fetch(videoUrl)
        .then(response => {
            if (!response.ok) {
                throw new Error(`HTTP ${response.status}: ${response.statusText}`);
            }
            return response.blob();
        })
        .then(blob => {
            const blobUrl = URL.createObjectURL(blob);
            const source = document.createElement('source');
            source.src = blobUrl;
            source.type = file.mime_type || 'video/mp4';
            video.appendChild(source);
            video.load();

            video.addEventListener('loadedmetadata', function() {
                adjustModalSize(video);
            });

            // 替换加载提示为视频播放器
            content.innerHTML = '';
            content.appendChild(video);
        })
        .catch(error => {
            console.error('加载视频失败:', error);
            content.innerHTML = `
                <div class="file-icon-large">${getFileIcon(file)}</div>
                <div class="text-center">
                    <p>文件名: ${escapeHtml(file.name)}</p>
                    <p>大小: ${formatFileSize(file.size)}</p>
                    <p>类型: ${file.mime_type || '未知'}</p>
                    <p class="text-danger">加载失败: ${error.message}</p>
                    <a href="${videoUrl}" class="btn btn-primary mt-3" download>
                        <i class="bi bi-download"></i> 下载文件
                    </a>
                </div>
            `;
        });
    } else {
        const downloadUrl = `${API_BASE_URL}/public/files/download/${file.id}`;
        content.innerHTML = `
            <div class="file-icon-large">${getFileIcon(file)}</div>
            <p>文件名: ${escapeHtml(file.name)}</p>
            <p>大小: ${formatFileSize(file.size)}</p>
            <p>类型: ${file.mime_type || '未知'}</p>
            <a href="${downloadUrl}" class="btn btn-primary mt-3" download>
                <i class="bi bi-download"></i> 下载文件
            </a>
        `;
    }

    // 显示模态框
    if (indexFilePreviewModalInstance) {
        indexFilePreviewModalInstance.show();
    }
}

// 调整模态框大小
function adjustModalSize(element) {
    const modalDialog = document.querySelector('#filePreviewModal .file-preview-dialog');
    const modalContent = document.querySelector('#filePreviewModal .file-preview-modal');

    if (!modalDialog || !modalContent || !element) return;

    const naturalWidth = element.naturalWidth || element.videoWidth || element.offsetWidth;
    const naturalHeight = element.naturalHeight || element.videoHeight || element.offsetHeight;

    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;

    const maxWidth = Math.min(naturalWidth, viewportWidth * 0.95 - 4 * 16);
    const maxHeight = Math.min(naturalHeight, viewportHeight * 0.95 - 8 * 16);

    const scaleX = maxWidth / naturalWidth;
    const scaleY = maxHeight / naturalHeight;
    const scale = Math.min(scaleX, scaleY, 1);

    const finalWidth = Math.min(naturalWidth * scale, maxWidth);
    const finalHeight = Math.min(naturalHeight * scale, maxHeight);

    const dialogWidth = Math.min(finalWidth + 3 * 16, viewportWidth * 0.95);
    modalDialog.style.maxWidth = `${dialogWidth}px`;
    modalDialog.style.width = 'auto';
}

// 获取文件图标
function getFileIcon(file) {
    const ext = (file.extension || '').toLowerCase();

    if (isImageFile(file)) {
        return '<i class="bi bi-image"></i>';
    }
    if (isVideoFile(file)) {
        return '<i class="bi bi-play-circle"></i>';
    }

    // 根据扩展名返回不同图标
    const iconMap = {
        'pdf': 'bi-file-earmark-pdf',
        'doc': 'bi-file-earmark-word',
        'docx': 'bi-file-earmark-word',
        'xls': 'bi-file-earmark-excel',
        'xlsx': 'bi-file-earmark-excel',
        'ppt': 'bi-file-earmark-ppt',
        'pptx': 'bi-file-earmark-ppt',
        'zip': 'bi-file-earmark-zip',
        'rar': 'bi-file-earmark-zip',
        'txt': 'bi-file-earmark-text',
        'json': 'bi-file-earmark-code',
        'js': 'bi-file-earmark-code',
        'html': 'bi-file-earmark-code',
        'css': 'bi-file-earmark-code',
    };

    const iconClass = iconMap[ext] || 'bi-file-earmark';
    return `<i class="bi ${iconClass}"></i>`;
}

// 渲染分页
function renderPagination(total, page, pageSize) {
    const container = document.getElementById('pagination');
    if (!container) return; // 如果没有分页容器，直接返回
    container.innerHTML = '';

    const paginationContainer = document.getElementById('paginationContainer');
    const totalPages = Math.ceil(total / pageSize);

    if (total <= pageSize) {
        if (paginationContainer) paginationContainer.style.display = 'none';
        return;
    }

    if (paginationContainer) paginationContainer.style.display = 'block';

    // 更新分页信息
    const paginationInfo = document.getElementById('paginationInfo');
    if (paginationInfo) {
        paginationInfo.textContent = `共 ${total} 个文件，第 ${page} / ${totalPages} 页`;
    }

    // 设置输入框的属性
    const pageInput = document.getElementById('pageInput');
    if (pageInput) {
        pageInput.max = totalPages;
        pageInput.min = 1;
        pageInput.placeholder = `1-${totalPages}`;
        // 移除之前的事件监听器，避免重复绑定
        pageInput.removeEventListener('keypress', handlePageInputKeyPress);
        pageInput.addEventListener('keypress', handlePageInputKeyPress);
    }
    const maxPages = 7;
    let startPage = Math.max(1, page - Math.floor(maxPages / 2));
    let endPage = Math.min(totalPages, startPage + maxPages - 1);

    if (endPage - startPage < maxPages - 1) {
        startPage = Math.max(1, endPage - maxPages + 1);
    }

    // 上一页
    if (page > 1) {
        const prevItem = document.createElement('li');
        prevItem.className = 'page-item';
        prevItem.innerHTML = `<a class="page-link" href="#" onclick="loadIndexFiles(${page - 1}); return false;"><i class="bi bi-chevron-left"></i></a>`;
        container.appendChild(prevItem);
    }

    // 第一页
    if (startPage > 1) {
        const firstItem = document.createElement('li');
        firstItem.className = 'page-item';
        firstItem.innerHTML = `<a class="page-link" href="#" onclick="loadIndexFiles(1); return false;">1</a>`;
        container.appendChild(firstItem);

        if (startPage > 2) {
            const ellipsis = document.createElement('li');
            ellipsis.className = 'page-item disabled';
            ellipsis.innerHTML = '<span class="page-link">...</span>';
            container.appendChild(ellipsis);
        }
    }

    // 页码
    for (let i = startPage; i <= endPage; i++) {
        const pageItem = document.createElement('li');
        pageItem.className = `page-item ${i === page ? 'active' : ''}`;
        pageItem.innerHTML = `<a class="page-link" href="#" onclick="loadIndexFiles(${i}); return false;">${i}</a>`;
        container.appendChild(pageItem);
    }

    // 最后一页
    if (endPage < totalPages) {
        if (endPage < totalPages - 1) {
            const ellipsis = document.createElement('li');
            ellipsis.className = 'page-item disabled';
            ellipsis.innerHTML = '<span class="page-link">...</span>';
            container.appendChild(ellipsis);
        }

        const lastItem = document.createElement('li');
        lastItem.className = 'page-item';
        lastItem.innerHTML = `<a class="page-link" href="#" onclick="loadIndexFiles(${totalPages}); return false;">${totalPages}</a>`;
        container.appendChild(lastItem);
    }

    // 下一页
    if (page < totalPages) {
        const nextItem = document.createElement('li');
        nextItem.className = 'page-item';
        nextItem.innerHTML = `<a class="page-link" href="#" onclick="loadIndexFiles(${page + 1}); return false;"><i class="bi bi-chevron-right"></i></a>`;
        container.appendChild(nextItem);
    }
}

// 加载指定页的索引文件（用于index.html）
function loadIndexFiles(page = 1) {
    indexCurrentPage = page;
    displayFilteredFiles();
}

// 处理页面输入框的回车键
function handlePageInputKeyPress(event) {
    if (event.key === 'Enter') {
        jumpToPage();
    }
}

// 跳转到指定页码
function jumpToPage() {
    const pageInput = document.getElementById('pageInput');
    const pageNum = parseInt(pageInput.value);
    const totalPages = Math.ceil(indexFilteredFiles.length / indexPageSize);

    if (pageNum >= 1 && pageNum <= totalPages) {
        loadIndexFiles(pageNum);
        pageInput.value = ''; // 清空输入框
    } else {
        alert(`请输入有效的页码 (1-${totalPages})`);
    }
}

// ============================================
// 展示页面和索引页面合并的JavaScript
// ============================================

// 全局变量和状态管理（合并自index.js）
let indexCurrentPage = 1;
let indexPageSize = 50;
let indexCurrentLayout = 'masonry'; // 默认使用瀑布流布局
let indexAllFiles = []; // 存储当前筛选条件下的所有文件数据（用于联动筛选）
let indexFilteredFiles = []; // 存储最终筛选后的文件
let indexIsLoading = false; // 防止重复加载
let indexHasMore = true; // 是否还有更多数据
let indexMasonryInstance = null; // Masonry实例
let indexFilePreviewModalInstance = null; // 文件预览模态框实例（单例模式）
let indexCurrentFilters = {
    category_id: '',
    album: '',
    subject: '',
    file_type: '',
    size: '',
    time: '',
    search: '',
    sort: 'time_desc',  // 默认按时间倒序
    layout: 'masonry'   // 默认瀑布流布局
};

// 全局变量和状态管理（合并自tag-files.js）
let currentTagId = null;
let currentTagPage = 1;
let tagPageSize = 24;
let currentTagLayout = 'masonry'; // 默认使用瀑布流布局
let tagMasonryInstance = null; // Masonry实例
let allTagFiles = []; // 存储所有标签文件的全局变量

// 全局错误处理（合并自tag-files.js）
window.addEventListener('error', function(e) {
    console.error('全局错误:', e.error);
    // 显示错误信息
    const loadingState = document.getElementById('loadingState');
    const emptyState = document.getElementById('emptyState');

    if (loadingState) loadingState.style.display = 'none';
    if (emptyState) {
        emptyState.style.display = 'block';
        const emptyText = emptyState.querySelector('.empty-text');
        if (emptyText) {
            emptyText.textContent = '页面加载出错，请刷新重试';
        }
    }
});

window.addEventListener('unhandledrejection', function(e) {
    console.error('未处理的Promise错误:', e.reason);
});

// 初始化索引页面（合并自index.js）

// 布局改变事件
function onLayoutChange(mode) {
    indexCurrentFilters.layout = mode;

    // 更新按钮状态
    document.querySelectorAll('.control-btn').forEach(btn => {
        btn.classList.remove('active');
    });
    const activeBtn = document.querySelector(`[data-mode="${mode}"]`);
    if (activeBtn) {
        activeBtn.classList.add('active');
    }

    // 切换容器布局类
    const container = document.getElementById('grid');
    if (container) {
        // 移除所有布局类
        container.classList.remove('masonry-layout', 'horizontal-layout', 'packery-layout', 'draggable-layout');
        // 添加新的布局类
        container.classList.add(`${mode}-layout`);

        // 布局改变时重新初始化
        setTimeout(() => {
            try {
                initMasonry();
            } catch (error) {
                console.error('布局改变时初始化失败:', error);
                // 使用CSS Grid后备方案
                applyCSSGridLayout(container, mode);
            }
        }, 100);
    }
}

// 初始化Masonry实例
function initMasonry() {
    const container = document.getElementById('grid');
    if (!container) {
        console.warn('grid 元素不存在');
        return;
    }

    // 确保容器可见
    container.classList.add('show');

    console.log('开始初始化Masonry，容器ID:', container.id, '布局:', indexCurrentFilters.layout);

    // 销毁现有实例
    destroyMasonry();

    // 检查Masonry是否可用
    if (typeof Masonry === 'undefined') {
        console.error('Masonry库不可用，无法初始化');
        return;
    }

    // 如果已经有 Masonry 实例，只需要重新布局
    if (indexMasonryInstance) {
        console.log('Masonry 实例已存在，调用 relayoutIndexMasonry');
        relayoutIndexMasonry();
        return;
    }

    console.log('等待图片加载完成后再初始化 Masonry...');

    try {
        // 使用 imagesLoaded 等待所有图片加载完成
        if (typeof imagesLoaded !== 'undefined') {
            imagesLoaded(container, function(instance) {
                console.log('所有图片已加载完成，开始初始化主页面 Masonry，加载的图片数量:', instance.images.length);

    try {
        // 获取Masonry配置
        const masonryConfig = getMasonryConfig(indexCurrentFilters.layout);

        console.log('创建Masonry实例，配置:', masonryConfig);

        // 创建新的Masonry实例
        indexMasonryInstance = new Masonry(container, masonryConfig);

        if (!indexMasonryInstance) {
            throw new Error('Masonry实例创建失败');
        }

        // 添加事件监听
        indexMasonryInstance.on('layoutComplete', function(items) {
                        console.log('主页面 Masonry布局完成，项目数量:', items ? items.length : 0);
        });

        indexMasonryInstance.on('removeComplete', function(items) {
                        console.log('主页面 Masonry移除完成，项目数量:', items ? items.length : 0);
        });

        console.log('Masonry实例初始化成功，类型:', typeof indexMasonryInstance, '方法:', typeof indexMasonryInstance.layout);

        // 将实例暴露到全局，方便调试
        window.indexMasonryInstance = indexMasonryInstance;

                    // 强制重新布局
        setTimeout(() => {
            if (indexMasonryInstance && typeof indexMasonryInstance.layout === 'function') {
                indexMasonryInstance.layout();
                console.log('初始布局已执行');
            }
        }, 50);

                } catch (masonryError) {
                    console.error('Masonry 初始化失败:', masonryError);
                    indexMasonryInstance = null;
                    // 回退到 CSS Grid 布局
                    applyCSSGridLayout(container, indexCurrentFilters.layout);
                }
            });
        } else {
            console.warn('imagesLoaded 库不可用，直接初始化 Masonry');
            // 如果没有 imagesLoaded，直接初始化（可能会有布局问题）
            const masonryConfig = getMasonryConfig(indexCurrentFilters.layout);
            indexMasonryInstance = new Masonry(container, masonryConfig);

            if (!indexMasonryInstance) {
                throw new Error('Masonry实例创建失败');
            }

            // 添加事件监听
            indexMasonryInstance.on('layoutComplete', function(items) {
                console.log('主页面 Masonry布局完成 (无图片加载等待)，项目数量:', items ? items.length : 0);
            });

            indexMasonryInstance.on('removeComplete', function(items) {
                console.log('主页面 Masonry移除完成 (无图片加载等待)，项目数量:', items ? items.length : 0);
            });

            console.log('Masonry实例初始化成功 (无图片加载等待)，类型:', typeof indexMasonryInstance, '方法:', typeof indexMasonryInstance.layout);
            window.indexMasonryInstance = indexMasonryInstance;

            setTimeout(() => {
                if (indexMasonryInstance && typeof indexMasonryInstance.layout === 'function') {
                    indexMasonryInstance.layout();
                    console.log('初始布局已执行');
                }
            }, 50);
        }

    } catch (error) {
        console.error('Masonry初始化失败:', error);
        indexMasonryInstance = null;
        // 回退到 CSS Grid 布局
        try {
            applyCSSGridLayout(container, indexCurrentFilters.layout);
        } catch (fallbackError) {
            console.error('CSS Grid 回退也失败:', fallbackError);
        }
    }
}

// 根据布局类型获取Masonry配置
function getMasonryConfig(layout) {
    // 基础配置
    const baseConfig = {
        itemSelector: '.grid-item',
        columnWidth: 300,
        gutter: 32,
        percentPosition: true,
        horizontalOrder: false,
        originLeft: true,
        originTop: true,
        fitWidth: false,
        transitionDuration: '0.4s',
        stagger: 30,
        visibleStyle: { transform: 'translateY(0)', opacity: 1 },
        hiddenStyle: { transform: 'translateY(20px)', opacity: 0 },
        resize: true,
        initLayout: true,
        containerStyle: { position: 'relative' }
    };

    // 布局特定的配置覆盖
    const layoutConfigs = {
        masonry: {
            columnWidth: 300,
            gutter: 32,
            percentPosition: true,
            fitWidth: true,
            transitionDuration: '0.3s',
            stagger: 15
        },

        cards: {
            columnWidth: 280,
            gutter: 24,
            transitionDuration: '0.4s',
            stagger: 20
        },

        gallery: {
            columnWidth: 320,
            gutter: 32,
            transitionDuration: '0.5s',
            stagger: 40
        },

        magazine: {
            columnWidth: 300,
            gutter: 32,
            percentPosition: true,
            horizontalOrder: true,
            transitionDuration: '0.4s',
            stagger: 25
        }
    };

    // 合并配置并返回
    const config = {
        ...baseConfig,
        ...(layoutConfigs[layout] || layoutConfigs.masonry)
    };

    console.log('Masonry配置生成:', layout, config);
    return config;
}

// 销毁Masonry实例
function destroyMasonry() {
    if (indexMasonryInstance) {
        indexMasonryInstance.destroy();
        indexMasonryInstance = null;
        console.log('Masonry实例已销毁');
    }
}

// CSS Grid后备布局函数
function applyCSSGridLayout(container, layout) {
    if (!container) return;

    console.log('applyCSSGridLayout: 开始应用 CSS Grid 布局，类型:', layout);

    // 重置可能的Masonry样式和类名
    container.style.cssText = '';
    container.className = 'files-container grid-layout';

    console.log('applyCSSGridLayout: 容器类名设置为:', container.className);

    // 根据布局类型应用不同的CSS Grid配置
    switch (layout) {
        case 'masonry':
            container.style.display = 'grid';
            container.style.gridTemplateColumns = 'repeat(auto-fill, minmax(280px, 1fr))';
            container.style.gap = '20px';
            container.style.justifyItems = 'center';
            break;

        case 'cards':
            container.style.display = 'grid';
            container.style.gridTemplateColumns = 'repeat(auto-fit, minmax(280px, 1fr))';
            container.style.gap = '24px';
            container.style.justifyItems = 'center';
            break;

        case 'gallery':
            container.style.display = 'grid';
            container.style.gridTemplateColumns = 'repeat(auto-fit, minmax(320px, 1fr))';
            container.style.gap = '32px';
            container.style.justifyItems = 'center';
            break;

        case 'magazine':
            container.style.display = 'grid';
            container.style.gridTemplateColumns = 'repeat(auto-fit, minmax(350px, 1fr))';
            container.style.gap = '25px';
            container.style.justifyItems = 'center';
            break;

        default:
            container.style.display = 'grid';
            container.style.gridTemplateColumns = 'repeat(auto-fill, minmax(280px, 1fr))';
            container.style.gap = '20px';
            container.style.justifyItems = 'center';
    }

    console.log(`应用CSS Grid布局: ${layout}`);
}

// 处理窗口大小变化
function handleResize() {
    // 处理主页面 Masonry
    if (indexMasonryInstance && indexCurrentFilters.layout) {
        console.log('窗口大小变化，重新布局主页面 Masonry');
        relayoutIndexMasonry();
    }

    // 处理标签页面 Masonry
    if (tagMasonryInstance) {
        console.log('窗口大小变化，重新布局标签页面 Masonry');
        tagMasonryInstance.layout();
        // 重新调整分页位置
        updatePaginationPosition();
    }
}

// 防抖函数
function debounce(func, wait) {
    let timeout;
    return function executedFunction(...args) {
        const later = () => {
            clearTimeout(timeout);
            func(...args);
        };
        clearTimeout(timeout);
        timeout = setTimeout(later, wait);
    };
}

// 分类改变事件
async function onCategoryChange() {
    const categoryId = document.getElementById('categoryFilter').value;
    indexCurrentFilters.category_id = categoryId;

    // 清空Album和Subject选择
    indexCurrentFilters.album = '';
    indexCurrentFilters.subject = '';
    document.getElementById('albumFilter').value = '';
    document.getElementById('subjectFilter').value = '';

    // 应用筛选
    applyFilters();
}

// Album改变事件
function onAlbumChange() {
    const album = document.getElementById('albumFilter').value;
    indexCurrentFilters.album = album;

    // 清空Subject选择
    indexCurrentFilters.subject = '';
    document.getElementById('subjectFilter').value = '';

    // 应用筛选
    applyFilters();
}

// Subject改变事件
function onSubjectChange() {
    indexCurrentFilters.subject = document.getElementById('subjectFilter').value;
    applyFilters();
}

// 文件类型改变事件
function onFileTypeChange() {
    indexCurrentFilters.file_type = document.getElementById('fileTypeFilter').value;
    applyFilters();
}

// 大小改变事件
function onSizeChange() {
    indexCurrentFilters.size = document.getElementById('sizeFilter').value;
    applyFilters();
}

// 时间改变事件
function onTimeChange() {
    indexCurrentFilters.time = document.getElementById('timeFilter').value;
    applyFilters();
}

// 排序改变事件
function onSortChange() {
    indexCurrentFilters.sort = document.getElementById('sortFilter').value;
    applyFilters();
}

// 按文件名排序
function sortByName(a, b, ascending = true) {
    // 检查当前是否选择了特定的 Album 或 Subject 筛选
    const hasAlbumFilter = indexCurrentFilters.album && indexCurrentFilters.album.trim() !== '';
    const hasSubjectFilter = indexCurrentFilters.subject && indexCurrentFilters.subject.trim() !== '';

    // 如果没有选择特定的 Album/Subject 筛选，则只按文件名排序
    if (!hasAlbumFilter && !hasSubjectFilter) {
        return smartFileNameSort(a.name || '', b.name || '', ascending);
    }

    // 获取Album和Subject信息
    const getAlbumSubject = (file) => {
        const extraInfo = getExtraInfo(file);
        if (!extraInfo) return { album: '', subject: '' };

        // 检查是否有uploaders数组（新数据结构）
        if (extraInfo.uploaders && Array.isArray(extraInfo.uploaders) && extraInfo.uploaders.length > 0) {
            const uploader = extraInfo.uploaders[0];
            return {
                album: uploader.album || '',
                subject: uploader.subject || ''
            };
        }

        // 检查是否直接有album和subject字段（旧数据结构）
        return {
            album: extraInfo.album || '',
            subject: extraInfo.subject || ''
        };
    };

    const aInfo = getAlbumSubject(a);
    const bInfo = getAlbumSubject(b);

    // 排序方向因子：正序为1，倒序为-1
    const direction = ascending ? 1 : -1;

    // 先按Album排序（使用智能排序）
    const albumCompare = smartFileNameSort(aInfo.album || '', bInfo.album || '', true);
    if (albumCompare !== 0) return albumCompare * direction;

    // Album相同，按Subject排序（使用智能排序）
    const subjectCompare = smartFileNameSort(aInfo.subject || '', bInfo.subject || '', true);
    if (subjectCompare !== 0) return subjectCompare * direction;

    // Album和Subject都相同，按文件名排序（使用智能排序）
    return smartFileNameSort(a.name || '', b.name || '', ascending);
}

// 按文件类型排序
function sortByType(a, b) {
    const getTypeOrder = (file) => {
        if (isImageFile(file)) return 1;
        if (isVideoFile(file)) return 2;
        return 3; // 其他文件
    };

    const aOrder = getTypeOrder(a);
    const bOrder = getTypeOrder(b);

    if (aOrder !== bOrder) return aOrder - bOrder;

    // 相同类型按文件名排序
    return (a.name || '').localeCompare(b.name || '');
}

// 智能文件名排序
function smartFileNameSort(a, b, ascending = true) {
    const nameA = a || '';
    const nameB = b || '';

    // 如果两个文件名完全相同，直接返回0
    if (nameA === nameB) return 0;

    // 对于包含括号数字的文件名，进行特殊处理
    const bracketRegex = /^(.+?)\s*\(\s*(\d+)\s*\)/;
    const matchA = nameA.match(bracketRegex);
    const matchB = nameB.match(bracketRegex);

    if (matchA && matchB) {
        // 两个文件名都包含括号数字，进行智能比较
        const prefixA = matchA[1].trim();
        const prefixB = matchB[1].trim();
        const numA = parseInt(matchA[2], 10);
        const numB = parseInt(matchB[2], 10);

        // 先比较前缀
        const prefixCompare = prefixA.localeCompare(prefixB);
        if (prefixCompare !== 0) {
            return ascending ? prefixCompare : -prefixCompare;
        }

        // 前缀相同，比较数字
        const numCompare = numA - numB;
        if (numCompare !== 0) {
            return ascending ? numCompare : -numCompare;
        }

        // 如果前缀和数字都相同，继续比较扩展名等
    }

    // 如果不包含括号数字或格式不匹配，使用标准分解排序
    const partsA = splitAlphaNumeric(nameA);
    const partsB = splitAlphaNumeric(nameB);

    // 逐部分比较
    const maxLength = Math.max(partsA.length, partsB.length);
    for (let i = 0; i < maxLength; i++) {
        const partA = partsA[i] || '';
        const partB = partsB[i] || '';

        // 如果一个部分为空，另一个不为空
        if (partA === '' && partB !== '') return ascending ? -1 : 1;
        if (partA !== '' && partB === '') return ascending ? 1 : -1;

        // 如果两个部分都是数字，进行数字比较
        if (isNumeric(partA) && isNumeric(partB)) {
            const numA = parseInt(partA, 10);
            const numB = parseInt(partB, 10);
            if (numA !== numB) {
                return ascending ? (numA - numB) : (numB - numA);
            }
        }
        // 如果一个是数字，一个是字母，数字优先
        else if (isNumeric(partA) && !isNumeric(partB)) {
            return ascending ? -1 : 1;
        }
        else if (!isNumeric(partA) && isNumeric(partB)) {
            return ascending ? 1 : -1;
        }
        // 如果都是字母，进行字符串比较
        else {
            const compare = partA.localeCompare(partB);
            if (compare !== 0) {
                return ascending ? compare : -compare;
            }
        }
    }

    return 0;
}

// 将字符串分解为字母和数字部分
function splitAlphaNumeric(str) {
    const parts = [];
    let currentPart = '';
    let isNumber = false;

    for (let i = 0; i < str.length; i++) {
        const char = str[i];
        const charIsNumber = /\d/.test(char);

        if (currentPart === '') {
            isNumber = charIsNumber;
            currentPart = char;
        } else if (charIsNumber === isNumber) {
            currentPart += char;
        } else {
            parts.push(currentPart);
            currentPart = char;
            isNumber = charIsNumber;
        }
    }

    if (currentPart !== '') {
        parts.push(currentPart);
    }

    return parts;
}

// 检查字符串是否为纯数字
function isNumeric(str) {
    return /^\d+$/.test(str);
}

// 辅助函数：安全获取extra_info
function getExtraInfo(file) {
    if (!file.extra_info) return null;
    // 如果extra_info是字符串，尝试解析
    if (typeof file.extra_info === 'string') {
        try {
            return JSON.parse(file.extra_info);
        } catch (e) {
            console.warn('解析extra_info失败:', e, file.extra_info);
            return null;
        }
    }
    // 如果已经是对象，直接返回
    return file.extra_info;
}

// 初始化标签文件页面（合并自tag-files.js）
async function initTagFilesPage() {
    try {
        console.log('初始化标签文件页面...');

        // 从URL参数获取标签ID
        const urlParams = new URLSearchParams(window.location.search);
        const tagId = urlParams.get('tag_id');

        if (!tagId) {
            throw new Error('缺少标签ID参数');
        }

        currentTagId = tagId;
        console.log('当前标签ID:', tagId);

        // 简化：直接使用标签ID作为标签名称显示（可以后续优化）
        updateTagPageInfo({ id: tagId, name: `标签 ${tagId}`, color: '#667eea' });

        // 加载标签下的文件
        await loadTagFiles(tagId);

        // 初始化键盘快捷键
        initTagFilesKeyboardShortcuts();

        // 初始化跳转输入框回车支持
        initJumpInputEnterSupport();

        console.log('标签文件页面初始化完成');
    } catch (error) {
        console.error('标签文件页面初始化失败:', error);

        // 显示错误状态
        const loadingState = document.getElementById('loadingState');
        const emptyState = document.getElementById('emptyState');

        if (loadingState) loadingState.style.display = 'none';
        if (emptyState) {
            emptyState.style.display = 'block';
            const emptyText = emptyState.querySelector('.empty-text');
            if (emptyText) {
                emptyText.textContent = `加载失败: ${error.message}`;
            }
        }
    }
}


// 更新页面标签信息
function updateTagPageInfo(tag) {
    try {
        // 更新页面标题
        const tagNameElement = document.getElementById('tagName');
        if (tagNameElement) {
            tagNameElement.innerHTML = `
                <span class="title-text">${escapeHtml(tag.name)}</span>
                <span class="title-underline"></span>
            `;
        }

        // 更新标签图标颜色
        const tagIconElement = document.getElementById('tagIcon');
        if (tagIconElement && tag.color) {
            tagIconElement.style.color = tag.color;
        }

        // 更新文件数量
        const fileCountElement = document.getElementById('fileCount');
        if (fileCountElement) {
            fileCountElement.innerHTML = `
                <i class="bi bi-hourglass-split"></i>
                <span>正在加载文件数据...</span>
            `;
        }

        console.log('页面标签信息更新完成');
    } catch (error) {
        console.error('更新页面标签信息失败:', error);
    }
}

// 加载标签下的文件
async function loadTagFiles(tagId) {
    try {
        console.log('开始加载所有标签文件:', tagId);

        // 如果已经加载过该标签的所有数据，直接使用缓存
        if (currentTagId === tagId && allTagFiles.length > 0) {
            console.log('使用缓存的数据，直接渲染当前页');
            renderTagFilesPage();
            return;
        }

        // 重置全局变量
        allTagFiles = [];
        currentTagId = tagId;

        // 显示加载状态并更新提示信息
        const loadingState = document.getElementById('loadingState');
        if (loadingState) {
            const loadingText = loadingState.querySelector('.loading-text');
            if (loadingText) {
                loadingText.textContent = '正在加载文件数据...';
            }
        }

        // 分页获取所有数据，直到获取完为止
        let page = 1;
        const pageSize = 1000; // 每次请求1000条，获取更多数据
        let hasMoreData = true;
        let totalLoaded = 0;

        console.log('开始分页获取所有标签文件数据...');

        while (hasMoreData) {
            const params = new URLSearchParams();
            params.append('tag_id', tagId);
            params.append('page', page.toString());
            params.append('page_size', pageSize.toString());

            console.log(`正在获取第 ${page} 页数据...`);

            try {
                const response = await publicApiRequest(`/public/files?${params.toString()}`);

                let currentPageFiles = [];
                if (response && response.files) {
                    currentPageFiles = response.files;
                } else if (Array.isArray(response)) {
                    currentPageFiles = response;
                }

                console.log(`第 ${page} 页获取到 ${currentPageFiles.length} 个文件`);

                if (currentPageFiles.length === 0) {
                    // 没有更多数据了
                    hasMoreData = false;
                    break;
                }

                // 添加到总数据中
                allTagFiles = allTagFiles.concat(currentPageFiles);
                totalLoaded += currentPageFiles.length;

                // 更新加载进度提示
                if (loadingState) {
                    const loadingText = loadingState.querySelector('.loading-text');
                    if (loadingText) {
                        // 如果API返回了总数，显示进度
                        if (response.total_count) {
                            const progress = Math.min(Math.round((totalLoaded / response.total_count) * 100), 100);
                            loadingText.textContent = `正在加载文件... ${progress}% (${totalLoaded}/${response.total_count})`;
                        } else {
                            loadingText.textContent = `已加载 ${totalLoaded} 个文件，正在继续加载...`;
                        }
                    }
                }

                // 如果返回的数据少于请求的数量，说明已经是最后一页
                if (currentPageFiles.length < pageSize) {
                    hasMoreData = false;
                    break;
                }

            } catch (pageError) {
                console.error(`获取第 ${page} 页数据时出错:`, pageError);
                // 继续尝试下一页，但记录错误
                hasMoreData = false;
                break;
            }

            page++;

            // 防止无限循环，最多加载100页
            if (page > 100) {
                console.warn('已达到最大加载页数限制 (100页)，停止加载');
                hasMoreData = false;
                break;
            }

            // 添加小延迟避免请求过于频繁
            await new Promise(resolve => setTimeout(resolve, 50));
        }

        console.log(`完成！总共加载到 ${allTagFiles.length} 个文件`);

        // 更新加载完成提示
        if (loadingState) {
            const loadingText = loadingState.querySelector('.loading-text');
            if (loadingText) {
                loadingText.textContent = `🎉 加载完成！共 ${allTagFiles.length} 个文件`;
                // 短暂显示完成状态后隐藏
                setTimeout(() => {
                    loadingState.style.display = 'none';
                }, 2000);
            }
        }

        // 更新文件计数
        const fileCountElement = document.getElementById('fileCount');
        if (fileCountElement) {
            fileCountElement.innerHTML = `
                <i class="bi bi-files"></i>
                <span>共 <strong>${allTagFiles.length}</strong> 个文件</span>
            `;
        }

        if (allTagFiles.length === 0) {
            // 显示空状态
            const emptyState = document.getElementById('emptyState');
            if (emptyState) emptyState.style.display = 'block';
            return;
        }

        // 隐藏加载状态（如果还没有隐藏）
        if (loadingState && loadingState.style.display !== 'none') {
            loadingState.style.display = 'none';
        }

        // 显示文件容器
        const filesContainer = document.getElementById('filesContainer');
        if (filesContainer) {
            filesContainer.style.display = 'block';
        }

        // 渲染当前页的文件
        renderTagFilesPage();

        // 显示分页（如果有多页）
        const totalPages = Math.ceil(allTagFiles.length / tagPageSize);
        if (totalPages > 1) {
            renderTagPagination(allTagFiles.length);
        }

    } catch (error) {
        console.error('加载标签文件失败:', error);
        throw error;
    }
}

// 渲染当前页的标签文件（前端分页）
function renderTagFilesPage() {
    if (allTagFiles.length === 0) {
        console.warn('没有标签文件数据');
        return;
    }

    // 计算当前页的文件范围
    const startIndex = (currentTagPage - 1) * tagPageSize;
    const endIndex = Math.min(startIndex + tagPageSize, allTagFiles.length);
    const pageFiles = allTagFiles.slice(startIndex, endIndex);

    console.log(`渲染第 ${currentTagPage} 页，共 ${Math.ceil(allTagFiles.length / tagPageSize)} 页，显示 ${pageFiles.length} 个文件 (范围: ${startIndex}-${endIndex-1})`);

    // 渲染当前页的文件
    renderTagFiles(pageFiles);
}

// 渲染标签文件
function renderTagFiles(files) {
    const container = document.getElementById('filesContainer');
    if (!container) {
        console.error('filesContainer 元素不存在');
        return;
    }

    // 清空容器
    container.innerHTML = '';

    if (!files || files.length === 0) {
        console.warn('renderTagFiles: 文件列表为空');
        return;
    }

    console.log('renderTagFiles: 开始渲染', files.length, '个文件');

    // 添加 Masonry sizing elements
    container.innerHTML = `
        <div class="grid-sizer"></div>
        <div class="gutter-sizer"></div>
    `;

    // 渲染文件项
    files.forEach((file, index) => {
        try {
            const fileItem = createFileItem(file, index);
            if (fileItem) {
                container.appendChild(fileItem);
            }
        } catch (error) {
            console.error(`渲染文件 ${file.id} 失败:`, error);
        }
    });

    console.log('renderTagFiles: 渲染完成，容器子元素数量:', container.children.length);

    // 添加渐进动画效果
    const fileItems = container.querySelectorAll('.grid-item');
    console.log('renderTagFiles: 找到', fileItems.length, '个文件项，开始添加显示动画');

    fileItems.forEach((item, index) => {
        setTimeout(() => {
            item.classList.add('show');
            console.log(`文件项 ${index + 1} 显示动画已触发`);
        }, Math.min(index * 30, 300)); // 限制最大延迟时间
    });

    // 初始化 Masonry 布局（等待图片加载完成）
        try {
            initTagMasonry();
        } catch (error) {
            console.error('Masonry 初始化失败:', error);
            // 回退到 CSS Grid 布局
            applyCSSGridLayout(container, currentTagLayout);
        }
}

// 初始化标签页面的 Masonry 布局
function initTagMasonry() {
    const container = document.getElementById('filesContainer');
    if (!container) return;

    try {
        // 如果已经有 Masonry 实例，只需要重新布局
        if (tagMasonryInstance) {
            console.log('Masonry 实例已存在，调用 relayoutTagMasonry');
            relayoutTagMasonry();
            return;
        }

        console.log('等待图片加载完成后再初始化 Masonry...');

        // 使用 imagesLoaded 等待所有图片加载完成
        if (typeof imagesLoaded !== 'undefined') {
            imagesLoaded(container, function(instance) {
                console.log('所有图片已加载完成，开始初始化 Masonry，加载的图片数量:', instance.images.length);

                try {
        // 初始化新的 Masonry 实例
        tagMasonryInstance = new Masonry(container, {
            itemSelector: '.grid-item',
            columnWidth: '.grid-sizer',
            gutter: '.gutter-sizer',
            percentPosition: true,
            horizontalOrder: false,
            stagger: 30,
            transitionDuration: '0.4s'
        });

        // 监听布局完成事件
        tagMasonryInstance.on('layoutComplete', function() {
            console.log('标签页面 Masonry 布局完成');
                        // 确保分页组件位置正确
                        updatePaginationPosition();
        });

        // 强制重新布局
        setTimeout(() => {
            if (tagMasonryInstance) {
                tagMasonryInstance.layout();
            }
                    }, 100);

                } catch (masonryError) {
                    console.error('Masonry 初始化失败:', masonryError);
                    // 回退到 CSS Grid 布局
                    applyCSSGridLayout(container, currentTagLayout);
                }
            });
        } else {
            console.warn('imagesLoaded 库不可用，直接初始化 Masonry');
            // 如果没有 imagesLoaded，直接初始化（可能会有布局问题）
            tagMasonryInstance = new Masonry(container, {
                itemSelector: '.grid-item',
                columnWidth: '.grid-sizer',
                gutter: '.gutter-sizer',
                percentPosition: true,
                horizontalOrder: false,
                stagger: 30,
                transitionDuration: '0.4s'
            });

            tagMasonryInstance.on('layoutComplete', function() {
                console.log('标签页面 Masonry 布局完成 (无图片加载等待)');
                updatePaginationPosition();
            });

            setTimeout(() => {
                if (tagMasonryInstance) {
                    tagMasonryInstance.layout();
                }
            }, 100);
        }

    } catch (error) {
        console.error('初始化标签页面 Masonry 失败:', error);
        console.log('回退到 CSS Grid 布局...');

        // 回退到 CSS Grid 布局
        try {
            applyCSSGridLayout(container, currentTagLayout);
            console.log('CSS Grid 布局应用成功');
        } catch (fallbackError) {
            console.error('CSS Grid 布局也失败:', fallbackError);
        }
    }
}

// 重新布局标签页面的 Masonry（用于分页切换）
function relayoutTagMasonry() {
    if (!tagMasonryInstance) {
        console.warn('没有 Masonry 实例需要重新布局');
        return;
    }

    const container = document.getElementById('filesContainer');
    if (!container) return;

    console.log('重新布局标签页面 Masonry，等待图片加载完成...');

    try {
        // 使用 imagesLoaded 等待当前页面的图片加载完成
        if (typeof imagesLoaded !== 'undefined') {
            imagesLoaded(container, function(instance) {
                console.log('分页切换后图片加载完成，重新布局 Masonry，加载的图片数量:', instance.images.length);

                try {
                    // 重新加载项目并布局
                    tagMasonryInstance.reloadItems();
                    tagMasonryInstance.layout();

                    // 更新分页位置
                    updatePaginationPosition();
                } catch (layoutError) {
                    console.error('重新布局失败:', layoutError);
                    // 回退到 CSS Grid 布局
                    applyCSSGridLayout(container, currentTagLayout);
                }
            });
        } else {
            console.warn('imagesLoaded 不可用，直接重新布局 Masonry');
            // 重新加载项目并布局
            tagMasonryInstance.reloadItems();
            tagMasonryInstance.layout();

            // 更新分页位置
            updatePaginationPosition();
        }
    } catch (error) {
        console.error('重新布局 Masonry 失败:', error);
        // 回退到 CSS Grid 布局
        try {
            applyCSSGridLayout(container, currentTagLayout);
        } catch (fallbackError) {
            console.error('CSS Grid 回退也失败:', fallbackError);
        }
    }
}

// 重新布局主页面 Masonry（用于筛选或重新加载）
function relayoutIndexMasonry() {
    if (!indexMasonryInstance) {
        console.warn('没有 Masonry 实例需要重新布局');
        return;
    }

    const container = document.getElementById('grid');
    if (!container) return;

    console.log('重新布局主页面 Masonry，等待图片加载完成...');

    try {
        // 使用 imagesLoaded 等待当前页面的图片加载完成
        if (typeof imagesLoaded !== 'undefined') {
            imagesLoaded(container, function(instance) {
                console.log('主页面图片加载完成，重新布局 Masonry，加载的图片数量:', instance.images.length);

                try {
                    // 重新加载项目并布局
                    indexMasonryInstance.reloadItems();
                    indexMasonryInstance.layout();
                } catch (layoutError) {
                    console.error('重新布局失败:', layoutError);
                    // 回退到 CSS Grid 布局
                    applyCSSGridLayout(container, indexCurrentFilters.layout);
                }
            });
        } else {
            console.warn('imagesLoaded 不可用，直接重新布局 Masonry');
            // 重新加载项目并布局
            indexMasonryInstance.reloadItems();
            indexMasonryInstance.layout();
        }
    } catch (error) {
        console.error('重新布局 Masonry 失败:', error);
        // 回退到 CSS Grid 布局
        try {
            applyCSSGridLayout(container, indexCurrentFilters.layout);
        } catch (fallbackError) {
            console.error('CSS Grid 回退也失败:', fallbackError);
        }
    }
}

// 更新分页组件位置，确保不与图片重叠
function updatePaginationPosition() {
    const paginationContainer = document.getElementById('paginationContainer');
    if (!paginationContainer) return;

    // 确保分页组件在 Masonry 布局完成后正确定位
    setTimeout(() => {
        // 强制重新计算位置
        paginationContainer.style.position = 'relative';
        paginationContainer.style.zIndex = '10';

        console.log('分页组件位置已更新');
    }, 50);
}

// 渲染标签分页
function renderTagPagination(totalCount) {
    const paginationContainer = document.getElementById('paginationContainer');
    if (!paginationContainer) return;

    const totalPages = Math.ceil(totalCount / tagPageSize);
    const pagination = paginationContainer.querySelector('#pagination');
    if (!pagination) return;

    // 确保currentTagPage在有效范围内
    if (currentTagPage < 1 || currentTagPage > totalPages) {
        console.warn(`currentTagPage ${currentTagPage} 超出范围，重置为1`);
        currentTagPage = 1;
    }

    // 更新分页信息
    const paginationInfo = document.getElementById('tagPaginationInfo');
    if (paginationInfo) {
        paginationInfo.textContent = `共 ${totalCount} 个文件，第 ${currentTagPage} / ${totalPages} 页`;
    }

    // 清空现有分页
    pagination.innerHTML = '';

    // 计算显示的页码范围（最多显示9个页码）
    let startPage = Math.max(1, currentTagPage - 4);
    let endPage = Math.min(totalPages, startPage + 8);

    // 调整起始页码，确保显示完整的9个页码（如果可能）
    if (endPage - startPage < 8) {
        startPage = Math.max(1, endPage - 8);
    }

    // 添加上一页按钮
    if (currentTagPage > 1) {
        const prevItem = document.createElement('li');
        prevItem.className = 'page-item';

        const prevLink = document.createElement('a');
        prevLink.className = 'page-link';
        prevLink.href = '#';
        prevLink.innerHTML = '<i class="bi bi-chevron-left"></i>';
        prevLink.setAttribute('aria-label', '上一页');
        prevLink.addEventListener('click', (e) => {
            e.preventDefault();
            loadTagFilesPage(currentTagPage - 1);
        });

        prevItem.appendChild(prevLink);
        pagination.appendChild(prevItem);
    }

    // 添加首页按钮（如果需要）
    if (startPage > 1) {
        const firstItem = document.createElement('li');
        firstItem.className = 'page-item';

        const firstLink = document.createElement('a');
        firstLink.className = 'page-link';
        firstLink.href = '#';
        firstLink.textContent = '1';
        firstLink.addEventListener('click', (e) => {
            e.preventDefault();
            loadTagFilesPage(1);
        });

        firstItem.appendChild(firstLink);
        pagination.appendChild(firstItem);

        if (startPage > 2) {
            const ellipsisItem = document.createElement('li');
            ellipsisItem.className = 'page-item disabled';

            const ellipsisSpan = document.createElement('span');
            ellipsisSpan.className = 'page-link';
            ellipsisSpan.textContent = '...';

            ellipsisItem.appendChild(ellipsisSpan);
            pagination.appendChild(ellipsisItem);
        }
    }

    // 生成页码链接
    for (let i = startPage; i <= endPage; i++) {
        const pageItem = document.createElement('li');
        pageItem.className = `page-item ${i === currentTagPage ? 'active' : ''}`;

        const pageLink = document.createElement('a');
        pageLink.className = 'page-link';
        pageLink.href = '#';
        pageLink.textContent = i;
        pageLink.addEventListener('click', (e) => {
            e.preventDefault();
            loadTagFilesPage(i);
        });

        pageItem.appendChild(pageLink);
        pagination.appendChild(pageItem);
    }

    // 添加末页按钮（如果需要）
    if (endPage < totalPages) {
        if (endPage < totalPages - 1) {
            const ellipsisItem = document.createElement('li');
            ellipsisItem.className = 'page-item disabled';

            const ellipsisSpan = document.createElement('span');
            ellipsisSpan.className = 'page-link';
            ellipsisSpan.textContent = '...';

            ellipsisItem.appendChild(ellipsisSpan);
            pagination.appendChild(ellipsisItem);
        }

        const lastItem = document.createElement('li');
        lastItem.className = 'page-item';

        const lastLink = document.createElement('a');
        lastLink.className = 'page-link';
        lastLink.href = '#';
        lastLink.textContent = totalPages;
        lastLink.addEventListener('click', (e) => {
            e.preventDefault();
            loadTagFilesPage(totalPages);
        });

        lastItem.appendChild(lastLink);
        pagination.appendChild(lastItem);
    }

    // 添加下一页按钮
    if (currentTagPage < totalPages) {
        const nextItem = document.createElement('li');
        nextItem.className = 'page-item';

        const nextLink = document.createElement('a');
        nextLink.className = 'page-link';
        nextLink.href = '#';
        nextLink.innerHTML = '<i class="bi bi-chevron-right"></i>';
        nextLink.setAttribute('aria-label', '下一页');
        nextLink.addEventListener('click', (e) => {
            e.preventDefault();
            loadTagFilesPage(currentTagPage + 1);
        });

        nextItem.appendChild(nextLink);
        pagination.appendChild(nextItem);
    }

    // 显示分页容器
    paginationContainer.style.display = 'block';
}

// 切换到指定页的标签文件（前端分页）
function loadTagFilesPage(page) {
    const totalPages = Math.ceil(allTagFiles.length / tagPageSize);

    if (page < 1 || page > totalPages) {
        console.warn(`页码 ${page} 超出范围 (1-${totalPages})`);
        return;
    }

    // 确保加载状态已隐藏
    const loadingState = document.getElementById('loadingState');
    if (loadingState) {
        loadingState.style.display = 'none';
    }

    currentTagPage = page;

    console.log(`切换到第 ${page} 页`);

    // 渲染当前页的文件
    renderTagFilesPage();

    // 给 DOM 更新一点时间，然后重新布局 Masonry
    setTimeout(() => {
        if (tagMasonryInstance) {
            console.log('分页切换后重新布局 Masonry');
            relayoutTagMasonry();
        }
    }, 50);

    // 更新分页信息
    const paginationInfo = document.getElementById('tagPaginationInfo');
    if (paginationInfo) {
        paginationInfo.textContent = `共 ${allTagFiles.length} 个文件，第 ${currentTagPage} / ${totalPages} 页`;
    }

    // 重新渲染分页按钮以更新active状态
    if (totalPages > 1) {
        renderTagPagination(allTagFiles.length);
    }

    // 滚动到页面顶部
    window.scrollTo({ top: 0, behavior: 'smooth' });
}

// 跳转到指定页面的标签文件
function jumpToTagPage() {
    const pageInput = document.getElementById('tagPageInput');
    if (!pageInput) return;

    const page = parseInt(pageInput.value);
    if (isNaN(page) || page < 1) {
        // 添加视觉反馈
        pageInput.classList.add('error');
        setTimeout(() => {
            pageInput.classList.remove('error');
        }, 1500);
        return;
    }

    const totalPages = Math.ceil(allTagFiles.length / tagPageSize);

    if (page > totalPages) {
        // 添加视觉反馈
        pageInput.classList.add('warning');
        pageInput.value = totalPages; // 自动修正为最大页码
        setTimeout(() => {
            pageInput.classList.remove('warning');
            pageInput.value = ''; // 清空输入框
        }, 2000);
        return;
    }

    // 添加成功跳转的视觉反馈
    const jumpBtn = document.querySelector('.page-jumper .btn-filter-primary');
    if (jumpBtn) {
        jumpBtn.textContent = '跳转中...';
        jumpBtn.style.background = 'linear-gradient(135deg, #28a745 0%, #20c997 100%)';
        setTimeout(() => {
            jumpBtn.textContent = '跳转';
            jumpBtn.style.background = '';
        }, 1000);
    }

    loadTagFilesPage(page);
    pageInput.value = ''; // 清空输入框
}

// 为跳转输入框添加回车键支持和额外功能
function initJumpInputEnterSupport() {
    const pageInput = document.getElementById('tagPageInput');
    const pageJumper = document.querySelector('.page-jumper');
    if (!pageInput || !pageJumper) return;

    // 聚焦时添加高亮效果
    pageInput.addEventListener('focus', function() {
        pageJumper.classList.add('has-focus');
    });

    // 失去焦点时移除高亮效果
    pageInput.addEventListener('blur', function() {
        pageJumper.classList.remove('has-focus');
    });

    // 回车键支持
    pageInput.addEventListener('keydown', function(e) {
        if (e.key === 'Enter') {
            e.preventDefault();
            jumpToTagPage();
        }
    });

    // 输入验证和自动修正
    pageInput.addEventListener('input', function(e) {
        const value = e.target.value;
        // 只允许数字
        const numericValue = value.replace(/[^0-9]/g, '');
        if (numericValue !== value) {
            e.target.value = numericValue;
        }

        // 移除错误状态
        e.target.classList.remove('error', 'warning');
    });

    // 失去焦点时自动跳转（如果有有效输入）
    pageInput.addEventListener('blur', function(e) {
        const value = e.target.value.trim();
        if (value && !isNaN(parseInt(value)) && parseInt(value) > 0) {
            jumpToTagPage();
        }
    });

    // 点击标签时聚焦输入框
    const jumperLabel = document.querySelector('.page-jumper-label');
    if (jumperLabel) {
        jumperLabel.addEventListener('click', function() {
            pageInput.focus();
            pageInput.select();
        });
        jumperLabel.style.cursor = 'pointer';
    }
}

// 为 tag-files 页面添加键盘快捷键支持
function initTagFilesKeyboardShortcuts() {
    if (allTagFiles.length === 0) return;

    document.addEventListener('keydown', function(e) {
        // 只在没有输入框聚焦时响应快捷键
        if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') {
            return;
        }

        const totalPages = Math.ceil(allTagFiles.length / tagPageSize);
        let newPage = currentTagPage;

        switch (e.key) {
            case 'ArrowLeft':
                e.preventDefault();
                newPage = Math.max(1, currentTagPage - 1);
                break;
            case 'ArrowRight':
                e.preventDefault();
                newPage = Math.min(totalPages, currentTagPage + 1);
                break;
            case 'Home':
                e.preventDefault();
                newPage = 1;
                break;
            case 'End':
                e.preventDefault();
                newPage = totalPages;
                break;
        }

        if (newPage !== currentTagPage) {
            loadTagFilesPage(newPage);
        }
    });
}

// 将函数暴露到全局作用域
window.initTagFilesPage = initTagFilesPage;

// ========== 预加载管理器 ==========
class PreloadManager {
    constructor() {
        this.preloadedPages = new Set();
        this.maxPreloadDistance = 2; // 预加载前后2页
        this.preloadCache = new Map();
    }

    // 预加载下一页数据
    async preloadPage(page) {
        if (this.preloadedPages.has(page) || page < 1) {
            return;
        }

        try {
            const cacheKey = this.getCacheKey(page);
            if (this.preloadCache.has(cacheKey)) {
                return; // 已在缓存中
            }

            // 异步预加载，不阻塞当前操作
            setTimeout(async () => {
                const search = document.getElementById('fileSearch')?.value || '';
                const categoryId = document.getElementById('categoryFilter')?.value || '';
                const albumFilter = document.getElementById('albumFilter')?.value || '';
                const subjectFilter = document.getElementById('subjectFilter')?.value || '';
                const fileTypeFilter = document.getElementById('fileTypeFilter')?.value || '';
                const sizeFilter = document.getElementById('sizeFilter')?.value || '';
                const timeFilter = document.getElementById('timeFilter')?.value || '';
                const sortFilter = document.getElementById('sortFilter')?.value || '';

                const params = new URLSearchParams({
                    page: page.toString(),
                    page_size: pageSize.toString()
                });

                // 添加所有筛选条件
                if (search) params.append('search', search);
                if (categoryId) params.append('category_id', categoryId);
                if (albumFilter) params.append('album', albumFilter);
                if (subjectFilter) params.append('subject', subjectFilter);
                if (fileTypeFilter) params.append('file_type', fileTypeFilter);
                if (sizeFilter) params.append('size_range', sizeFilter);
                if (timeFilter) params.append('time_range', timeFilter);
                if (sortFilter) params.append('sort', sortFilter);

                const response = await apiRequest(`${API_BASE_URL}/files?${params}`);
                if (response.ok) {
                    const data = await response.json();
                    if (data.code === 0) {
                        // 缓存预加载的数据
                        this.preloadCache.set(cacheKey, data.data);
                        this.preloadedPages.add(page);
                        console.log(`预加载完成：第${page}页`);
                    }
                }
            }, 100); // 延迟100ms执行，避免影响当前页面的加载

        } catch (error) {
            console.warn('预加载失败:', error);
        }
    }

    // 获取缓存的页面数据
    getCachedPage(page) {
        const cacheKey = this.getCacheKey(page);
        return this.preloadCache.get(cacheKey);
    }

    // 生成缓存键
    getCacheKey(page) {
        const filters = {
            search: document.getElementById('fileSearch')?.value || '',
            category: document.getElementById('categoryFilter')?.value || '',
            album: document.getElementById('albumFilter')?.value || '',
            subject: document.getElementById('subjectFilter')?.value || '',
            fileType: document.getElementById('fileTypeFilter')?.value || '',
            size: document.getElementById('sizeFilter')?.value || '',
            time: document.getElementById('timeFilter')?.value || '',
            sort: document.getElementById('sortFilter')?.value || ''
        };
        return `${page}-${JSON.stringify(filters)}`;
    }

    // 清除缓存（当筛选条件改变时）
    clearCache() {
        this.preloadedPages.clear();
        this.preloadCache.clear();
    }

    // 智能预加载（基于当前页面位置）
    smartPreload(currentPage, totalPages) {
        const pagesToPreload = [];

        // 预加载前后几页
        for (let i = 1; i <= this.maxPreloadDistance; i++) {
            if (currentPage + i <= totalPages) {
                pagesToPreload.push(currentPage + i);
            }
            if (currentPage - i >= 1) {
                pagesToPreload.push(currentPage - i);
            }
        }

        // 限制同时预加载的数量
        pagesToPreload.slice(0, 3).forEach(page => {
            this.preloadPage(page);
        });
    }
}

// 创建全局预加载实例
const preloadManager = new PreloadManager();

