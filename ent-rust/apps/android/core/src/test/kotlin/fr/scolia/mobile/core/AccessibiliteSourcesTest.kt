package fr.scolia.mobile.core

import java.io.File
import kotlin.test.Test
import kotlin.test.assertTrue

/** Garde d'accessibilité (socle 11, MB13) : TalkBack doit annoncer ce qui se touche et ce que montre une image. */
class AccessibiliteSourcesTest {
    private val sources = File("../app/src/main/kotlin").walkTopDown().filter { it.extension == "kt" }.toList()

    @Test
    fun toutElementCliquableAUnRole() {
        assertTrue(sources.isNotEmpty(), "sources de l'appli introuvables")
        val fautes = sources.flatMap { f ->
            f.readLines().mapIndexedNotNull { i, l -> if (l.contains(".clickable") && !l.contains("import ") && !l.contains("role = ")) "${f.name}:${i + 1}" else null }
        }
        assertTrue(fautes.isEmpty(), "`clickable` sans `role` : $fautes")
    }

    @Test
    fun touteImageSansDescriptionEnRecoitUneParSemantics() {
        val fautes = sources.flatMap { f ->
            val l = f.readLines()
            l.indices.filter { l[it].contains("Image(") || l[it].contains("asImageBitmap(), contentDescription = null") }.mapNotNull { i ->
                val bloc = l.subList(i, minOf(i + 4, l.size)).joinToString(" ")
                if (bloc.contains("contentDescription = null") && !bloc.contains("semantics {")) "${f.name}:${i + 1}" else null
            }
        }
        assertTrue(fautes.isEmpty(), "image muette : $fautes")
    }
}
