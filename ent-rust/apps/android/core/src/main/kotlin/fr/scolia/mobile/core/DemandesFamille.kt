package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Famille : « Signaler un changement » (socle 4, lot A7) ----------
// Sources : `ent-types/src/dossier_suivi.rs`, `ent-api/src/dossier_suivi.rs`, règles dans `ent-db/src/dossier_demandes.rs`,
// écran web `modules/demandes_famille`. La famille dépose, le secrétariat décide : rien ne s'applique sans lui. Coordonnées :
// lecture directe, jamais gardées sur le téléphone ; la saisie reste en mémoire seulement.

@Serializable
data class ChampsDemande(
    val adresse: String? = null,
    val nom: String? = null,
    val prenom: String? = null,
    val telephone: String? = null,
    val relation: String? = null,
    val texte: String? = null,
    val assureur: String? = null,
    @SerialName("numero_contrat") val numeroContrat: String? = null,
    val garanties: List<String> = emptyList(),
    val du: String? = null,
    val au: String? = null,
)

@Serializable
data class DemandeFamilleBody(
    @SerialName("eleve_id") val eleveId: String,
    val cible: String,
    val champs: ChampsDemande,
)

/** `GET /dossier/demandes-famille/mes`. `statut` : `en_attente`, `acceptee`, `refusee`, `retiree`. */
@Serializable
data class DemandeFamille(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val cible: String,
    val champs: ChampsDemande = ChampsDemande(),
    val statut: String,
    @SerialName("decision_motif") val decisionMotif: String? = null,
    @SerialName("cree_le") val creeLe: String,
)

/** Saisie brute du formulaire ; les dates sont en `jj/mm/aaaa`. */
data class SaisieChangement(
    val adresse: String = "",
    val prenom: String = "",
    val nom: String = "",
    val telephone: String = "",
    val relation: String = "",
    val texte: String = "",
    val assureur: String = "",
    val contrat: String = "",
    val du: String = "",
    val au: String = "",
    val civile: Boolean = true,
    val accident: Boolean = false,
)

object DemandesFamille {
    val MODULE = Module("CHANGEMENTS", "Signaler un changement", 112, "liste")

    /** Famille seulement (le serveur exige un responsable lié à l'élève). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    private val CIBLES = listOf("adresse", "contact_urgence", "remise", "responsable", "situation", "assurance")

    /** « Venir chercher l'enfant » n'est proposé qu'à qui peut autoriser les sorties (le serveur le revérifie). */
    fun cibles(peutAutoriserSorties: Boolean): List<String> = CIBLES.filter { it != "remise" || peutAutoriserSorties }

    fun libelleCible(c: String) = when (c) {
        "adresse" -> "Mon adresse"
        "contact_urgence" -> "Ajouter un contact d'urgence"
        "remise" -> "Autoriser une personne à venir chercher l'enfant"
        "responsable" -> "Signaler un changement de responsable"
        "situation" -> "Signaler un changement de situation"
        "assurance" -> "Déclarer l'assurance scolaire"
        else -> "Demande"
    }

    fun libelleStatut(s: String) = when (s) {
        "en_attente" -> "En attente"
        "acceptee" -> "Acceptée"
        "refusee" -> "Refusée"
        "retiree" -> "Retirée"
        else -> s
    }

    fun retirable(d: DemandeFamille) = d.statut == "en_attente"

    /** Message de saisie incomplète, ou `null`. Le serveur revérifie tout. */
    fun erreur(cible: String, s: SaisieChangement): String? = when (cible) {
        "adresse" -> if (s.adresse.isBlank()) "Indiquez votre nouvelle adresse." else null
        "contact_urgence", "remise" -> when {
            s.nom.isBlank() || s.telephone.isBlank() || s.relation.isBlank() -> "Indiquez le nom, le téléphone et le lien avec l'enfant."
            s.relation.trim().length > 60 -> "Le lien avec l'enfant : 60 caractères au plus."
            else -> null
        }
        "responsable", "situation" -> if (s.texte.trim().length !in 5..1000) "Expliquez le changement (5 à 1000 caractères)." else null
        "assurance" -> {
            val du = Formulaires.dateIso(s.du)
            val au = Formulaires.dateIso(s.au)
            when {
                s.assureur.isBlank() -> "Indiquez le nom de l'assureur."
                du == null || au == null -> "Indiquez les deux dates (jj/mm/aaaa)."
                au < du -> "La date de fin précède la date de début."
                !s.civile && !s.accident -> "Cochez au moins une garantie."
                else -> null
            }
        }
        else -> "Choisissez ce que vous voulez signaler."
    }

    /** Corps à envoyer : seuls les champs de la `cible` partent (minimisation) ; `null` si la saisie est incomplète. */
    fun corps(eleveId: String, cible: String, s: SaisieChangement): DemandeFamilleBody? {
        if (erreur(cible, s) != null) return null
        fun t(v: String) = v.trim().ifEmpty { null }
        val champs = when (cible) {
            "adresse" -> ChampsDemande(adresse = t(s.adresse))
            "contact_urgence", "remise" -> ChampsDemande(prenom = t(s.prenom), nom = t(s.nom), telephone = t(s.telephone), relation = t(s.relation))
            "responsable", "situation" -> ChampsDemande(texte = t(s.texte))
            else -> ChampsDemande(
                assureur = t(s.assureur),
                numeroContrat = t(s.contrat),
                du = Formulaires.dateIso(s.du),
                au = Formulaires.dateIso(s.au),
                garanties = listOfNotNull("responsabilite_civile".takeIf { s.civile }, "individuelle_accident".takeIf { s.accident }),
            )
        }
        return DemandeFamilleBody(eleveId, cible, champs)
    }

    /** Contenu d'une demande en une ligne. */
    fun resume(c: ChampsDemande): String {
        val p = listOfNotNull(c.adresse, c.prenom, c.nom, c.telephone, c.relation, c.texte, c.assureur, c.numeroContrat).toMutableList()
        if (c.du != null && c.au != null) p.add("du ${dateCourte(c.du)} au ${dateCourte(c.au)}")
        c.garanties.forEach { p.add(if (it == "responsabilite_civile") "responsabilité civile" else "individuelle accident") }
        return p.joinToString(" · ")
    }

    private fun dateCourte(iso: String) = iso.take(10).split("-").let { if (it.size == 3) "${it[2]}/${it[1]}/${it[0]}" else iso }

    const val MENTION_SANTE = "Le secrétariat vous demandera les pièces utiles. N'écrivez aucune donnée de santé."
    const val MENTION_VERIFICATION = "Votre demande est vérifiée par le secrétariat avant d'être enregistrée."

    fun intention(b: DemandeFamilleBody) = "changement:${b.eleveId}:${b.cible}:${b.champs.hashCode()}"
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.mesDemandesFamille(): List<DemandeFamille> =
    get("/dossier/demandes-famille/mes", ListSerializer(DemandeFamille.serializer()))

/** 201 sans corps. */
suspend fun ApiClient.deposerDemandeFamille(corps: DemandeFamilleBody, cle: String? = null) {
    envoyerSansReponse("POST", "/dossier/demandes-famille/mes", json.encodeToString(DemandeFamilleBody.serializer(), corps), cle)
}

/** 204. */
suspend fun ApiClient.retirerDemandeFamille(id: String, cle: String? = null) {
    postSansReponse("/dossier/demandes-famille/mes/${ApiClient.seg(id)}/retirer", null, cle)
}
