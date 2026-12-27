package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Clés et casiers (socle 44, lot RM5) : consultation de « mes clés, mon casier » ----------
// Source : `ent-types/src/materiel_cles.rs` (`MesClesDto`). Lecture seule : remises, pertes et casiers se gèrent
// sur le web (D-003). Aucun code de casier n'existe côté serveur.

@Serializable
data class MaCle(
    @SerialName("pret_id") val pretId: String,
    val etiquette: String,
    val libelle: String,
    val ouvre: List<String> = emptyList(),
    @SerialName("detenteur_externe") val detenteurExterne: String? = null,
    val debut: String,
    @SerialName("retour_prevu") val retourPrevu: String,
    val recue: Boolean = false,
)

@Serializable
data class MonCasier(
    val numero: String,
    @SerialName("lieu_libelle") val lieuLibelle: String? = null,
    /** `cle`, `code` ou `cadenas`. */
    val fermeture: String,
    val du: String,
)

@Serializable
data class MesCles(val cles: List<MaCle> = emptyList(), val casiers: List<MonCasier> = emptyList())

object MaterielCles {
    val MODULE = Module("MES_CLES", "Mes clés et mon casier", 128, "materiel")

    val DECLARATION: DeclarationModule = declarer(MODULE) { it.profil == Profil.PERSONNEL || it.profil == Profil.ELEVE }

    fun libelleFermeture(f: String): String = when (f) {
        "cle" -> "Fermeture à clé"
        "code" -> "Fermeture à code"
        "cadenas" -> "Cadenas personnel"
        else -> "Autre fermeture"
    }

    fun detailCle(c: MaCle): String = buildList {
        if (c.ouvre.isNotEmpty()) add("Ouvre : ${c.ouvre.joinToString(", ")}")
        c.detenteurExterne?.let { add("Confiée à $it") }
        if (!c.recue) add("Réception à confirmer sur le web")
    }.joinToString(" · ")
}

suspend fun ApiClient.mesCles(): MesCles = get("/materiel/cles/moi", MesCles.serializer())
