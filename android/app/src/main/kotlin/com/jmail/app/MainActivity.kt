package com.jmail.app

import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.jmail.app.ui.theme.JmailTheme

/**
 * M4 工程骨架占位页：Compose 最小三栏自适应（sm/md/lg，对齐 docs/06-harmonyos.md §3 断点口径）。
 * 骨架红线（AGENTS.md 架构红线 2）：UI 层零协议、零 SQL；后续一切数据经 core/bindings（UniFFI）。
 */
class MainActivity : ComponentActivity() {
    companion object {
        private const val TAG = "JmailNative"

        init {
            // M1-W14b 冒烟准备：显式 dlopen UniFFI cdylib（cargo-ndk 三 ABI 产物，
            // src/main/jniLibs/<abi>/libjmail_api.so）。加载失败仅告警不阻塞骨架启动；
            // M2 完整接线（05 §3.1）：JNA 依赖 + core/bindings/android sourceSets 启用后，
            // 由生成代码 JNA Native.load("jmail_api") 接管，本占位删除。
            try {
                System.loadLibrary("jmail_api")
                Log.i(TAG, "libjmail_api.so loaded")
            } catch (e: UnsatisfiedLinkError) {
                Log.w(TAG, "libjmail_api.so not available yet: ${e.message}")
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            JmailTheme {
                JmailSkeletonApp()
            }
        }
    }
}

/** 断点口径（与鸿蒙端 06 §3.1 一致）：<600 sm / 600–840 md / >=840 lg。 */
private enum class Breakpoint { SM, MD, LG }

@Composable
private fun JmailSkeletonApp() {
    Scaffold { innerPadding ->
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            val bp = when {
                maxWidth >= 840.dp -> Breakpoint.LG
                maxWidth >= 600.dp -> Breakpoint.MD
                else -> Breakpoint.SM
            }
            Row(modifier = Modifier.fillMaxSize()) {
                if (bp == Breakpoint.LG) {
                    SkeletonPane(
                        title = stringResource(R.string.pane_folders),
                        note = stringResource(R.string.pane_folders_note),
                        modifier = Modifier.weight(0.25f)
                    )
                }
                SkeletonPane(
                    title = stringResource(R.string.pane_list),
                    note = stringResource(R.string.skeleton_note),
                    modifier = Modifier.weight(if (bp == Breakpoint.SM) 1f else 0.4f)
                )
                if (bp != Breakpoint.SM) {
                    SkeletonPane(
                        title = stringResource(R.string.pane_read),
                        note = stringResource(R.string.pane_read_note),
                        modifier = Modifier.weight(if (bp == Breakpoint.LG) 0.35f else 0.6f)
                    )
                }
            }
        }
    }
}

@Composable
private fun SkeletonPane(title: String, note: String, modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Card(modifier = Modifier.fillMaxWidth().padding(16.dp)) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text(text = title, style = MaterialTheme.typography.titleLarge)
                Text(text = note, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
