package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Factures fournisseurs à viser (socle 48, lots CG6a/CG21b ; fiche CG-M1, tranche « visa ») ----------
// Sources : `ent-types/src/comptabilite_achats.rs` (`FactureFournisseurDto`, `FactureDetailDto`, `OuvrirLitigeBody`) et
// `ent-api/src/comptabilite_achats.rs`. Le visa mobile donne le « bon à payer » d'une facture rapprochée, ou ouvre un litige
// avec un motif. Le serveur décide de tout : droits (`factures_fournisseurs.valider`, puis `budget.voter` au-delà du seuil de
// direction), séparation des tâches (le déposant ne vise pas sa propre facture, R-CG23), état. Le dépôt, le rapprochement,
// l'acceptation d'écart, les paiements et les écritures restent sur le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class FactureAViser(
    val id: String,
    val numero: String,
    /** `facture` ou `avoir`. */
    val nature: String = "facture",
    @SerialName("fournisseur_nom") val fournisseurNom: String = "",
    @SerialName("reference_fournisseur") val referenceFournisseur: String = "",
    @SerialName("date_facture") val dateFacture: String = "",
    @SerialName("date_echeance") val dateEcheance: String = "",
    @SerialName("total_ht_centimes") val totalHtCentimes: Long = 0,
    @SerialName("total_ttc_centimes") val totalTtcCentimes: Long = 0,
    /** `a_rapprocher`, `rapprochee`, `bloquee`, `litige`, `bon_a_payer_1`, `bon_a_payer`, `payee`, `annulee`. */
    val etat: String,
    @SerialName("blocage_motif") val blocageMotif: String? = null,
    @SerialName("blocage_detail") val blocageDetail: String? = null,
    /** `comptable` ou `direction`. */
    @SerialName("niveau_bap") val niveauBap: String = "comptable",
)

@Serializable
data class LigneFactureAViser(
    val designation: String,
    val quantite: Int = 0,
    @SerialName("total_ht_centimes") val totalHtCentimes: Long = 0,
    @SerialName("compte_numero") val compteNumero: String = "",
)

@Serializable
data class RapprochementAViser(
    /** `conforme`, `ecart` ou `sans_commande`. */
    val resultat: String,
    @SerialName("ecart_prix_centimes") val ecartPrixCentimes: Long = 0,
    @SerialName("lignes_hors_commande") val lignesHorsCommande: Int = 0,
    @SerialName("lignes_non_recues") val lignesNonRecues: Int = 0,
    @SerialName("dans_tolerance") val dansTolerance: Boolean = true,
    @SerialName("accepte_motif") val accepteMotif: String? = null,
)

@Serializable
data class DetailFactureAViser(
    val facture: FactureAViser,
    val lignes: List<LigneFactureAViser> = emptyList(),
    val rapprochement: RapprochementAViser? = null,
)

@Serializable
data class OuvrirLitigeAViserBody(
    val motif: String,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object FacturesAViser {
    const val PREFIXE_CHEMINS = "/comptabilite/achats/factures"

    val MODULE = Module("FACTURES_A_VISER", "Factures à viser", 156, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("factures_fournisseurs.valider") || c.a("budget.voter"))
    }

    /** États présentés au visa : rapprochée (premier visa) et premier visa donné (visa de la direction). */
    val ETATS_A_VISER = listOf("rapprochee", "bon_a_payer_1")

    fun libelleEtat(e: String): String = when (e) {
        "a_rapprocher" -> "À rapprocher"
        "rapprochee" -> "Rapprochée"
        "bloquee" -> "Bloquée"
        "litige" -> "En litige"
        "bon_a_payer_1" -> "Premier visa donné"
        "bon_a_payer" -> "Bon à payer"
        "payee" -> "Payée"
        "annulee" -> "Annulée"
        else -> e
    }

    fun libelleRapprochement(r: RapprochementAViser): String = when (r.resultat) {
        "conforme" -> "Conforme à la commande et aux réceptions"
        "ecart" -> "Écart de ${Bourses.euros(r.ecartPrixCentimes)} avec la commande" +
            (if (r.dansTolerance) " (dans la tolérance)" else " (hors tolérance)") +
            (if (r.lignesNonRecues > 0) ", ${r.lignesNonRecues} ligne(s) non reçue(s)" else "") +
            (if (r.lignesHorsCommande > 0) ", ${r.lignesHorsCommande} ligne(s) hors commande" else "")
        "sans_commande" -> "Sans commande rattachée"
        else -> r.resultat
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    /** Montant signé : un avoir s'affiche en négatif. */
    fun montant(f: FactureAViser): String = Bourses.euros(if (f.nature == "avoir") -f.totalTtcCentimes else f.totalTtcCentimes)

    fun visable(f: FactureAViser): Boolean = f.etat in ETATS_A_VISER

    /** Libellé du bouton : le second visa est celui de la direction. */
    fun libelleVisa(f: FactureAViser): String = if (f.etat == "bon_a_payer_1") "Visa de la direction : bon à payer" else "Bon à payer"

    /** Un litige exige un motif d'au moins 5 caractères utiles ; `null` rend le bouton inactif. */
    fun litige(motif: String): OuvrirLitigeAViserBody? {
        val m = motif.trim().take(500)
        return if (m.length >= 5) OuvrirLitigeAViserBody(m) else null
    }

    fun intention(verbe: String, id: String): String = "factures-$verbe:$id"
}

// ---------- Appels ----------

suspend fun ApiClient.facturesAViser(etat: String): List<FactureAViser> =
    get("/comptabilite/achats/factures?etat=${ApiClient.q(etat)}", ListSerializer(FactureAViser.serializer()))

suspend fun ApiClient.detailFactureAViser(id: String): DetailFactureAViser =
    get("/comptabilite/achats/factures/${ApiClient.seg(id)}", DetailFactureAViser.serializer())

suspend fun ApiClient.bonAPayerFacture(id: String, cle: String? = null): DetailFactureAViser =
    post("/comptabilite/achats/factures/${ApiClient.seg(id)}/bon-a-payer", "{}", DetailFactureAViser.serializer(), cle = cle)

suspend fun ApiClient.ouvrirLitigeFacture(id: String, corps: OuvrirLitigeAViserBody, cle: String? = null): DetailFactureAViser =
    post(
        "/comptabilite/achats/factures/${ApiClient.seg(id)}/litige",
        json.encodeToString(OuvrirLitigeAViserBody.serializer(), corps),
        DetailFactureAViser.serializer(),
        cle = cle,
    )
