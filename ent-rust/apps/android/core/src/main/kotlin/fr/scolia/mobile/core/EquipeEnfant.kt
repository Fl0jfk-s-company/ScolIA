package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- L'équipe de mon enfant (personnels, socle 6, lots P5 et P12 ; PRS-70) ----------
// Source : `ent-types/src/personnels_equipes.rs` (`EquipeCalculeeDto`), `GET /personnels/equipes/calculee?nature=eleve`. Le serveur
// ne rend à une famille que l'équipe de SON enfant, à un élève que la sienne, avec des désignations adaptées (identité
// restreinte) ; jamais de coordonnées. Rien n'est gardé hors ligne.

@Serializable
data class RaisonEquipe(val code: String, val libelle: String? = null)

@Serializable
data class MembreEquipe(
    @SerialName("agent_id") val agentId: String,
    val nom: String? = null,
    val raisons: List<RaisonEquipe> = emptyList(),
)

@Serializable
data class EquipeCalculee(val jour: String, val membres: List<MembreEquipe> = emptyList())

/** Logique d'écran pure. Miroir : `EquipeEnfant.swift`. */
object EquipeEnfant {
    val MODULE = Module("EQUIPE_ENFANT", "Les enseignants", 211, "personne")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val VIDE = "L'équipe n'est pas encore connue. Elle apparaîtra dès que les cours seront attribués."

    fun nom(m: MembreEquipe): String = m.nom?.takeIf { it.isNotBlank() } ?: "Membre de l'équipe"

    /** « Potions, professeur principal » ; un remplaçant est dit. */
    fun roles(m: MembreEquipe): String = m.raisons.map { r ->
        val libelle = r.libelle?.takeIf { it.isNotBlank() }
        when (r.code) {
            "suppleant" -> libelle?.let { "$it (remplacement)" } ?: "Remplacement"
            "responsable_groupe" -> libelle?.let { "Groupe $it" } ?: "Responsable de groupe"
            "mission" -> libelle ?: "Mission"
            else -> libelle ?: "Enseignant"
        }
    }.distinct().joinToString(", ")

    /** Les missions (professeur principal, référent…) d'abord : ce sont les personnes à qui s'adresser. */
    fun trier(l: List<MembreEquipe>): List<MembreEquipe> =
        l.sortedWith(compareByDescending<MembreEquipe> { m -> m.raisons.any { it.code == "mission" } }.thenBy { nom(it).lowercase() })
}

suspend fun ApiClient.equipeDeLEleve(eleveId: String): EquipeCalculee =
    get("/personnels/equipes/calculee?nature=eleve&cible_id=${ApiClient.q(eleveId)}", EquipeCalculee.serializer())
