package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Offres partenaires côté famille : suivre ses inscriptions et les annuler. L'inscription (questions, engagement,
// signature) et la gestion par l'équipe restent sur le web (D-003). Le serveur décide des droits.

@Serializable
data class InscriptionPartenaire(
    val id: String,
    val offre: String,
    val eleve: String,
    /** `soumise`, `validee`, `refusee` ou `annulee`. */
    val statut: String,
    /** `attente`, `regle`, `exonere` ou `rembourse`. */
    val paiement: String,
    val note: String = "",
)

@Serializable
data class OffrePartenaire(val id: String, val titre: String, val resume: String = "", val ouverte: Boolean = false)

@Serializable
data class OffreFamille(@SerialName("offre") val offre: OffrePartenaire)

@Serializable
data class PartenariatsFamille(
    val offres: List<OffreFamille> = emptyList(),
    val inscriptions: List<InscriptionPartenaire> = emptyList(),
)

suspend fun ApiClient.partenariatsFamille(): PartenariatsFamille = get("/famille/partenariats", PartenariatsFamille.serializer())

suspend fun ApiClient.annulerPartenariat(id: String) {
    postSansReponse("/famille/partenariats/inscriptions/${ApiClient.seg(id)}/annuler", "{}")
}

object Partenariats {
    val MODULE = Module("PARTENARIATS", "Offres partenaires", 169, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE, 16) { it.profil == Profil.FAMILLE }

    fun statut(s: String): String = when (s) {
        "soumise" -> "À valider"
        "validee" -> "Validée"
        "refusee" -> "Refusée"
        "annulee" -> "Annulée"
        else -> "Autre"
    }

    fun paiement(s: String): String = when (s) {
        "attente" -> "Paiement en attente"
        "regle" -> "Réglé"
        "exonere" -> "Exonéré"
        "rembourse" -> "Remboursé"
        else -> "Autre"
    }

    fun annulable(statut: String): Boolean = statut == "soumise" || statut == "validee"
}
