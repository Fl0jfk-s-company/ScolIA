package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- « Qui appeler ? » : numéros professionnels de l'établissement ----------
// Sources : `ent-types/src/annuaire_tel.rs` et `ent-api` (`/personnels/telephones`). Le mobile cherche et appelle ; la
// liste se tient sur le web. Les numéros d'urgence sont dans l'application : ils restent là sans réseau.

@Serializable
data class NumeroTel(
    val id: String,
    val libelle: String,
    val categorie: String = "service",
    val poste: String? = null,
    @SerialName("ligne_directe") val ligneDirecte: String? = null,
    val portable: String? = null,
    val synonymes: String? = null,
)

/** Logique d'écran pure (testée hors Android) : même recherche que sur le web. */
object QuiAppeler {
    const val CHEMIN = "/personnels/telephones"

    val MODULE = Module("QUI_APPELER", "Qui appeler ?", 136, "personne")

    /** Droit `personnels.annuaire`, comme l'annuaire interne. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("personnels.annuaire") }

    val URGENCES: List<Pair<String, String>> = listOf(
        "SAMU" to "15",
        "Police, gendarmerie" to "17",
        "Pompiers" to "18",
        "Urgence européenne" to "112",
        "Urgence par SMS (sourds et malentendants)" to "114",
        "Enfance en danger" to "119",
        "Harcèlement et cyberharcèlement" to "3018",
    )

    fun simplifier(s: String): String = java.text.Normalizer.normalize(s.lowercase(), java.text.Normalizer.Form.NFD)
        .replace(Regex("\\p{Mn}+"), "")

    private fun distance(a: String, b: String, max: Int): Int {
        if (kotlin.math.abs(a.length - b.length) > max) return max + 1
        val ligne = IntArray(b.length + 1) { it }
        a.forEachIndexed { i, ca ->
            var diag = ligne[0]
            ligne[0] = i + 1
            b.forEachIndexed { j, cb ->
                val haut = ligne[j + 1]
                ligne[j + 1] = minOf(diag + if (ca != cb) 1 else 0, haut + 1, ligne[j] + 1)
                diag = haut
            }
        }
        return ligne[b.length]
    }

    private fun score(cherche: String, connu: String): Int? {
        if (connu.startsWith(cherche)) return 0
        if (connu.contains(cherche)) return 1
        val max = when {
            cherche.length <= 3 -> return null
            cherche.length <= 7 -> 1
            else -> 2
        }
        val d = minOf(distance(cherche, connu, max), distance(cherche, connu.take(cherche.length), max))
        return if (d <= max) 1 + d else null
    }

    /** Les entrées qui répondent à tous les mots saisis, les plus proches d'abord. */
    fun chercher(liste: List<NumeroTel>, saisie: String): List<NumeroTel> {
        val mots = simplifier(saisie).split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (mots.isEmpty()) return liste
        return liste.mapNotNull { n ->
            val connus = simplifier(listOfNotNull(n.libelle, n.synonymes, n.poste, n.ligneDirecte).joinToString(" "))
                .split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
            var total = 0
            for (m in mots) total += connus.mapNotNull { score(m, it) }.minOrNull() ?: return@mapNotNull null
            total to n
        }.sortedBy { it.first }.map { it.second }
    }

    /** Numéros que l'on peut composer : un poste interne ne s'appelle pas depuis un téléphone extérieur. */
    fun appelables(n: NumeroTel): List<Pair<String, String>> =
        listOfNotNull(n.ligneDirecte?.let { "Ligne directe" to it }, n.portable?.let { "Portable" to it })

    /** Dans « +33 (0)2 35… », le « (0) » ne se compose pas. */
    fun lienTel(numero: String): String = "tel:" +
        (if (numero.trimStart().startsWith("+")) numero.replace("(0)", "") else numero).filter { it.isDigit() || it == '+' }
}

// ---------- Appels ----------

suspend fun ApiClient.numerosTelephone(): List<NumeroTel> = get(QuiAppeler.CHEMIN, ListSerializer(NumeroTel.serializer()))
