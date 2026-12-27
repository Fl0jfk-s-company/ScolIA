package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Famille : procurations temporaires (socle 4, lot A5) ----------
// Sources : `ent-types/src/remise_gestes.rs`, `ent-api/src/remise_gestes.rs`, règles dans `ent-db/src/remise_gestes.rs`.
// Le titulaire demande, le secrétariat valide ; la révocation est immédiate. Noms et téléphones de tiers : lecture directe,
// jamais gardés sur le téléphone.

@Serializable
data class ProcurationDemande(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val telephone: String? = null,
    val relation: String,
    val du: String,
    val au: String,
    val droits: List<String>,
)

/** `GET /famille/procurations`. `statut` : `demandee`, `active`, `refusee`, `revoquee`, `terminee`. */
@Serializable
data class Procuration(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val nom: String,
    val prenom: String,
    val telephone: String? = null,
    val relation: String,
    val du: String,
    val au: String,
    val droits: List<String> = emptyList(),
    val statut: String,
    @SerialName("refus_motif") val refusMotif: String? = null,
    @SerialName("cree_le") val creeLe: String,
)

/** Saisie brute ; les dates sont en `jj/mm/aaaa`. */
data class SaisieProcuration(
    val prenom: String = "",
    val nom: String = "",
    val telephone: String = "",
    val relation: String = "",
    val du: String = "",
    val au: String = "",
    val droits: Set<String> = emptySet(),
)

object Procurations {
    val MODULE = Module("PROCURATIONS", "Procurations", 146, "personne")

    /** Famille seulement ; le serveur exige un titulaire de l'autorité parentale. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    private val DROITS = listOf("remise", "recevoir_urgences", "justifier_absence", "signer_quotidien")

    fun droitsProposables(peutAutoriserSorties: Boolean): List<String> = DROITS.filter { it != "remise" || peutAutoriserSorties }

    fun libelleDroit(d: String) = when (d) {
        "remise" -> "Venir chercher l'enfant"
        "recevoir_urgences" -> "Être appelée en cas d'urgence"
        "justifier_absence" -> "Justifier une absence"
        "signer_quotidien" -> "Signer les autorisations courantes"
        else -> "Autre"
    }

    fun libelleStatut(s: String) = when (s) {
        "demandee" -> "En attente de validation"
        "active" -> "Validée"
        "refusee" -> "Refusée"
        "revoquee" -> "Retirée"
        "terminee" -> "Terminée"
        else -> s
    }

    fun revocable(p: Procuration) = p.statut == "demandee" || p.statut == "active"

    /** Message de saisie, ou `null`. Le serveur revérifie tout (dont trois mois au plus). */
    fun erreur(s: SaisieProcuration, aujourdhui: LocalDate): String? {
        if (s.prenom.isBlank() || s.nom.isBlank() || s.relation.isBlank()) return "Indiquez le prénom, le nom et le lien avec l'enfant."
        if (s.relation.trim().length > 60) return "Le lien avec l'enfant : 60 caractères au plus."
        val du = Formulaires.dateIso(s.du)?.let(LocalDate::parse)
        val au = Formulaires.dateIso(s.au)?.let(LocalDate::parse)
        if (du == null || au == null) return "Les deux dates sont obligatoires (jj/mm/aaaa)."
        if (du.isBefore(aujourdhui)) return "La date de début est passée."
        if (au.isBefore(du)) return "La date de fin précède la date de début."
        if (au.isAfter(du.plusMonths(3))) return "Trois mois au plus."
        if (s.droits.isEmpty()) return "Cochez au moins un droit."
        return null
    }

    fun corps(eleveId: String, s: SaisieProcuration, aujourdhui: LocalDate): ProcurationDemande? {
        if (erreur(s, aujourdhui) != null) return null
        return ProcurationDemande(
            eleveId = eleveId,
            nom = s.nom.trim(),
            prenom = s.prenom.trim(),
            telephone = s.telephone.trim().ifEmpty { null },
            relation = s.relation.trim(),
            du = Formulaires.dateIso(s.du)!!,
            au = Formulaires.dateIso(s.au)!!,
            droits = DROITS.filter { it in s.droits },
        )
    }

    fun intention(b: ProcurationDemande) = "procuration:${b.hashCode()}"
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.mesProcurations(): List<Procuration> =
    get("/famille/procurations", ListSerializer(Procuration.serializer()))

/** 201 sans corps. */
suspend fun ApiClient.demanderProcuration(corps: ProcurationDemande, cle: String? = null) {
    envoyerSansReponse("POST", "/famille/procurations", json.encodeToString(ProcurationDemande.serializer(), corps), cle)
}

/** 204 : effet immédiat. */
suspend fun ApiClient.revoquerProcuration(id: String, cle: String? = null) {
    postSansReponse("/famille/procurations/${ApiClient.seg(id)}/revoquer", null, cle)
}
