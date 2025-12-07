/**
 * 首页专用初始化脚本
 * 包含导航栏功能初始化和模态框管理
 */

// 初始化导航栏功能
document.addEventListener('DOMContentLoaded', function() {
    console.log('初始化导航栏功能...');
    console.log('Bootstrap 可用:', typeof bootstrap !== 'undefined');
    console.log('jQuery 可用:', typeof $ !== 'undefined');

    // 确保导航栏折叠按钮在小屏幕上可以正常点击
    const navbarToggler = document.querySelector('.navbar-toggler');
    const navbarCollapse = document.getElementById('navbarNav');

    console.log('导航栏切换按钮:', navbarToggler);
    console.log('导航栏折叠容器:', navbarCollapse);

    if (navbarToggler && navbarCollapse) {
        // 确保按钮有正确的样式
        navbarToggler.style.position = 'relative';
        navbarToggler.style.zIndex = '1040';

        console.log('导航栏切换按钮样式已设置');

        // 点击导航链接后自动关闭折叠菜单（移动端）
        const navLinks = document.querySelectorAll('.navbar-nav .nav-link');
        navLinks.forEach(link => {
            link.addEventListener('click', function() {
                if (window.innerWidth < 992) {
                    // 延迟一点时间确保链接跳转正常进行
                    setTimeout(() => {
                        if (typeof bootstrap !== 'undefined' && bootstrap.Collapse) {
                            const collapseInstance = bootstrap.Collapse.getInstance(navbarCollapse);
                            if (collapseInstance) {
                                collapseInstance.hide();
                            }
                        } else if (typeof $ !== 'undefined' && $.fn.collapse) {
                            $(navbarCollapse).collapse('hide');
                        }
                    }, 100);
                }
            });
        });

        // 点击外部区域关闭导航栏（移动端）
        document.addEventListener('click', function(e) {
            if (window.innerWidth < 992) {
                const isClickInsideNav = e.target.closest('.navbar');
                if (!isClickInsideNav && navbarCollapse.classList.contains('show')) {
                    if (typeof bootstrap !== 'undefined' && bootstrap.Collapse) {
                        const collapseInstance = bootstrap.Collapse.getInstance(navbarCollapse);
                        if (collapseInstance) {
                            collapseInstance.hide();
                        }
                    } else if (typeof $ !== 'undefined' && $.fn.collapse) {
                        $(navbarCollapse).collapse('hide');
                    }
                }
            }
        });

        console.log('导航栏功能已初始化');

        // 确保 jQuery 和 Bootstrap Collapse 可用
        if (typeof $ !== 'undefined' && $.fn.collapse) {
            console.log('Bootstrap Collapse 插件可用');
            // 初始化 collapse 功能
            $(navbarCollapse).collapse({
                toggle: false
            });
        } else {
            console.warn('Bootstrap Collapse 插件不可用');
        }
    } else {
        console.error('导航栏元素未找到');
    }
});

// 修复Bootstrap模态框焦点管理和关闭功能
document.addEventListener('DOMContentLoaded', function() {
    // 修复模态框焦点管理问题
    $('.modal').on('hide.bs.modal', function(e) {
        var modal = $(this);
        // 立即处理焦点，避免aria-hidden警告
        if (modal.has(document.activeElement).length > 0) {
            // 尝试找到触发模态框的按钮并聚焦到它
            var modalId = modal.attr('id');
            var triggerBtn = $('[data-bs-target="#' + modalId + '"], [data-target="#' + modalId + '"], [href="#' + modalId + '"]').first();
            if (triggerBtn.length > 0) {
                triggerBtn.focus();
            } else {
                // 如果找不到触发按钮，将焦点移出模态框
                document.activeElement.blur();
            }
        }
    });

    // 确保文件预览模态框的关闭按钮能正常工作
    const filePreviewModal = document.getElementById('filePreviewModal');
    if (filePreviewModal) {
        // 为关闭按钮添加额外的点击事件处理
        const closeBtn = filePreviewModal.querySelector('.btn-close-custom');
        if (closeBtn) {
            closeBtn.addEventListener('click', function(e) {
                e.preventDefault();
                e.stopPropagation();

                // 使用 Bootstrap Modal API 关闭
                const modalElement = document.getElementById('filePreviewModal');
                if (modalElement) {
                    // 尝试使用 Bootstrap 5 的方式
                    if (typeof bootstrap !== 'undefined' && bootstrap.Modal) {
                        const modalInstance = bootstrap.Modal.getInstance(modalElement);
                        if (modalInstance) {
                            modalInstance.hide();
                        } else {
                            // 如果没有实例，创建一个并立即关闭
                            const newModal = new bootstrap.Modal(modalElement);
                            newModal.hide();
                        }
                    } else {
                        // Bootstrap 4 的方式
                        $(modalElement).modal('hide');
                    }
                }
            });
        }

        // 清理：当模态框关闭时，清理 blob URL 以释放内存
        filePreviewModal.addEventListener('hidden.bs.modal', function() {
            const content = document.getElementById('filePreviewContent');
            if (content) {
                // 查找所有使用 blob URL 的图片和视频
                const images = content.querySelectorAll('img[src^="blob:"]');
                const videos = content.querySelectorAll('video source[src^="blob:"]');

                images.forEach(img => {
                    if (img.src.startsWith('blob:')) {
                        URL.revokeObjectURL(img.src);
                    }
                });

                videos.forEach(source => {
                    if (source.src.startsWith('blob:')) {
                        URL.revokeObjectURL(source.src);
                    }
                });

                // 清理视频元素的 blob URL
                const videoElements = content.querySelectorAll('video');
                videoElements.forEach(video => {
                    if (video.src && video.src.startsWith('blob:')) {
                        URL.revokeObjectURL(video.src);
                    }
                });
            }
        });
    }

    console.log('Modal focus management and close button handlers initialized for index');
});
