package com.read.core.network

import okhttp3.HttpUrl.Companion.toHttpUrl

fun normalizeServerAddress(raw: String): String {
    val input = raw.trim()
    require(input.isNotEmpty()) { "请输入服务器地址" }

    val candidate = if ("://" in input) input else "http://$input"
    val url = candidate.toHttpUrl()
    require(url.username.isEmpty() && url.password.isEmpty()) { "地址中不能包含用户名或密码" }
    require(url.query == null && url.fragment == null) { "地址中不能包含查询参数或锚点" }

    return url.toString().trimEnd('/')
}
