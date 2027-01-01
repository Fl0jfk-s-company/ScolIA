package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Mes démarches : dossiers d'admission (inscriptions, socle 3) ----------
// Source : `ent-types/src/inscriptions.rs`, `inscriptions_decisions.rs`, `inscriptions_contrat.rs`.

@Serializable
data class JetonDemarche(val jeton: String = "")

@Serializable
data class ResumeDemarche(
    val id: String,
    val nature: String = "",
    val statut: String = "",
    @SerialName("eleve_nom") val eleveNom: String = "",
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("niveau_demande") val niveauDemande: String? = null,
    val reference: String = "",
    @SerialName("pieces_manquantes") val piecesManquantes: Long = 0,
)

@Serializable
data class EspaceDemarches(val dossiers: List<ResumeDemarche> = emptyList())

@Serializable
data class PropositionPlace(
    val statut: String = "",
    @SerialName("repondre_avant") val repondreAvant: String? = null,
)

@Serializable
data class ConditionDemarche(val libelle: String = "", val remplie: Boolean = false)

@Serializable
data class DecisionDemarche(
    val publiee: Boolean = false,
    val sens: String? = null,
    val offre: String? = null,
    @SerialName("motif_communique") val motifCommunique: String? = null,
    val reserve: String? = null,
    @SerialName("position_attente") val positionAttente: Long? = null,
    val proposition: PropositionPlace? = null,
    val conditions: List<ConditionDemarche> = emptyList(),
    val actions: List<String> = emptyList(),
)

@Serializable
data class ContratDemarche(
    val id: String = "",
    val texte: String = "",
    val empreinte: String = "",
    @SerialName("signe_le") val signeLe: String? = null,
    @SerialName("signataire_nom") val signataireNom: String? = null,
)

@Serializable
data class CorpsReponsePlace(val reponse: String)

@Serializable
data class CorpsSignatureContrat(val nom: String, val empreinte: String, val accepte: Boolean)

/** Ce que l'écran montre d'un dossier : la décision publiée, le contrat proposé, les pièces. */
data class DetailDemarche(
    val decision: DecisionDemarche,
    val contrat: ContratDemarche?,
    val pieces: List<PieceADeposer>,
)

object Demarches {
    val MODULE = Module("MES_DEMARCHES", "Mes démarches", 291, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val MESSAGE_COUPURE = "Le geste n'est peut-être pas parti. Rouvrez le dossier avant de recommencer."

    /** Les réinscriptions ont leur propre écran. */
    fun admissions(e: EspaceDemarches): List<ResumeDemarche> = e.dossiers.filter { it.nature == "admission" }

    fun titre(d: ResumeDemarche): String = listOf(d.elevePrenom, d.eleveNom).filter { it.isNotBlank() }.joinToString(" ")

    fun libelleStatut(statut: String): String = when (statut) {
        "deposee" -> "Demande déposée"
        "en_instruction" -> "À l'étude"
        "incomplet" -> "Dossier à compléter"
        "liste_attente" -> "Sur liste d'attente"
        "admis" -> "Admis"
        "refusee" -> "Non admis"
        "validee" -> "Inscription validée"
        "retiree", "desiste" -> "Demande retirée"
        else -> "En cours"
    }

    fun detail(d: ResumeDemarche): String =
        listOfNotNull(libelleStatut(d.statut), d.niveauDemande?.takeIf { it.isNotBlank() }, d.reference.takeIf { it.isNotBlank() })
            .joinToString(" · ")

    fun libelleSens(sens: String?): String = when (sens) {
        "admis", "admis_sous_reserve" -> "Votre enfant est admis"
        "liste_attente" -> "Votre demande est sur liste d'attente"
        "refus", "refuse" -> "Votre demande n'est pas retenue"
        else -> "Décision de l'établissement"
    }

    fun peutRepondre(d: DecisionDemarche) = "repondre" in d.actions

    fun aSigner(c: ContratDemarche?) = c != null && c.signeLe == null

    fun erreurSignature(nom: String, accepte: Boolean): String? = when {
        nom.trim().length < 3 -> "Écrivez votre nom et votre prénom."
        !accepte -> "Cochez la case d'acceptation du contrat."
        else -> null
    }
}

/** Ouvre l'espace des démarches avec la session courante : le jeton rendu accompagne les requêtes suivantes. */
suspend fun ApiClient.ouvrirDemarches(cle: String? = null): String =
    postSansCorps("/preinscription/session", JetonDemarche.serializer(), cle).jeton

suspend fun ApiClient.mesDemarches(jeton: String): EspaceDemarches =
    decoder(avecDemarche("GET", "/preinscription/moi", null, jeton), EspaceDemarches.serializer())

suspend fun ApiClient.detailDemarche(jeton: String, id: String): DetailDemarche {
    val base = "/preinscription/dossiers/${ApiClient.seg(id)}"
    val decision = decoder(avecDemarche("GET", "$base/decision", null, jeton), DecisionDemarche.serializer())
    val brut = avecDemarche("GET", "$base/contrat", null, jeton)
    val contrat = if (brut.isBlank() || brut.trim() == "null") null else decoder(brut, ContratDemarche.serializer())
    val pieces = decoder(
        avecDemarche("GET", "$base/pieces-attendues", null, jeton),
        kotlinx.serialization.builtins.ListSerializer(PieceADeposer.serializer()),
    )
    return DetailDemarche(decision, contrat, pieces)
}

suspend fun ApiClient.repondrePlace(jeton: String, id: String, reponse: String, cle: String? = null) {
    avecDemarche(
        "POST",
        "/preinscription/dossiers/${ApiClient.seg(id)}/proposition/repondre",
        json.encodeToString(CorpsReponsePlace.serializer(), CorpsReponsePlace(reponse)),
        jeton,
        cle,
    )
}

suspend fun ApiClient.signerContrat(jeton: String, id: String, corps: CorpsSignatureContrat, cle: String? = null) {
    avecDemarche(
        "POST",
        "/preinscription/dossiers/${ApiClient.seg(id)}/contrat/signer",
        json.encodeToString(CorpsSignatureContrat.serializer(), corps),
        jeton,
        cle,
    )
}

suspend fun ApiClient.deposerPieceDemarche(jeton: String, id: String, code: String, corps: DepotFichiers, cle: String? = null) {
    avecDemarche(
        "POST",
        "/preinscription/dossiers/${ApiClient.seg(id)}/pieces/${ApiClient.seg(code)}/fichiers",
        json.encodeToString(DepotFichiers.serializer(), corps),
        jeton,
        cle,
    )
}

// ---------- Portes ouvertes : pointage des visiteurs au code ----------

object AccueilPortesOuvertes {
    val MODULE = Module("PORTES_OUVERTES", "Portes ouvertes", 292, "personne")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.aEtablissement("inscriptions.gerer") || c.aEtablissement("accueil.visiteurs"))
    }

    private const val PREFIXE = "ENT-PO:"
    private val UUID_RE = Regex("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")

    /** L'identifiant de visite lu dans un code, ou `null` si ce n'est pas un code de visite. */
    fun visite(code: String): String? =
        code.trim().takeIf { it.startsWith(PREFIXE) }?.removePrefix(PREFIXE)?.takeIf { UUID_RE.matches(it) }

    const val CODE_INCONNU = "Ce n'est pas un code de visite des portes ouvertes."
}

suspend fun ApiClient.pointerVisiteur(visite: String, cle: String? = null) =
    postSansReponse("/portes-ouvertes/gestion/visites/${ApiClient.seg(visite)}/venu", cle = cle)
