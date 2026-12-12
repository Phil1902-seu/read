package com.read.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.read.core.db.ReaderTheme

internal val ReadingPaper = Color(0xFFE7E3D8)
internal val ReadingPaperText = Color(0xFF343C40)
internal val ReadingPaperMuted = Color(0xFF7B827F)

internal data class ReadingPalette(
    val paper: Color,
    val text: Color,
    val muted: Color,
)

internal fun readingPalette(theme: ReaderTheme): ReadingPalette = when (theme) {
    ReaderTheme.Day -> ReadingPalette(
        paper = Color(0xFFF7F4EC),
        text = Color(0xFF2B3236),
        muted = Color(0xFF7A8285),
    )
    ReaderTheme.Parchment -> ReadingPalette(
        paper = ReadingPaper,
        text = ReadingPaperText,
        muted = ReadingPaperMuted,
    )
    ReaderTheme.EyeCare -> ReadingPalette(
        paper = Color(0xFFDCE6D2),
        text = Color(0xFF2E3B2E),
        muted = Color(0xFF6C7A66),
    )
    ReaderTheme.Night -> ReadingPalette(
        paper = Color(0xFF101A28),
        text = Color(0xFFC9D4E2),
        muted = Color(0xFF73839A),
    )
}

private val ReadColors = darkColorScheme(
    primary = Color(0xFFCFE6FF),
    onPrimary = Color(0xFF0B2345),
    secondary = Color(0xFFC3D3E6),
    onSecondary = Color(0xFF0B2345),
    background = Color(0xFF0E192B),
    onBackground = Color(0xFFE7EDF5),
    surface = Color(0xFF0C1626),
    onSurface = Color(0xFFE7EDF5),
    surfaceVariant = Color(0xFF14243A),
    onSurfaceVariant = Color(0xFF9EACBD),
    outline = Color(0xFF35475E),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
)

private val ReadTypography = Typography(
    headlineMedium = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 30.sp,
        lineHeight = 38.sp,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        lineHeight = 30.sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 17.sp,
        lineHeight = 24.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 16.sp,
        lineHeight = 26.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 14.sp,
        lineHeight = 22.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp,
        lineHeight = 22.sp,
    ),
)

@Composable
fun ReadTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = ReadColors,
        typography = ReadTypography,
        content = content,
    )
}
