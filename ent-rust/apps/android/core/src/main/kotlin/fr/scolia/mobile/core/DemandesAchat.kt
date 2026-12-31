package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import java.math.BigDecimal
import java.math.RoundingMode

// ---------- Comptabilité (socle 48, lot CG3) : demandes d'achat, créer et valider depuis le mobile (CGA-150, CGA-156) ----------
// Sources : `ent-api/src/comptabilite_achats.rs` (demandes), `ent-types/src/comptabilite_achats.rs`. Version « quotidienne » : un
// membre du personnel crée une demande courte, la soumet, suit son état ; un responsable voit celles de son pôle avec les
// contrôles (disponible, dépassement, doublon probable, devis) et valide, refuse ou renvoie. Le serveur juge tout : droit
// `achats.demander` / `achats.valider` / `budget.voter`, jamais sa propre demande (R-CG23), niveau requis, motifs obligatoires.
// Les montants circulent en centimes entiers. Le catalogue, les devis joints, les commandes et la réception restent sur le web.
// Lecture directe, aucune copie hors ligne.

@Serializable
data class DemandeAchat(
    val id: String,
    val numero: String,
    val objet: String,
    /** `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `commandee`, `close` ou `annulee`. */
    val etat: String,
    @SerialName("total_ttc_centimes") val totalTtcCentimes: Long = 0,
    /** Prochaine étape attendue : `responsable` ou `direction`. */
    @SerialName("etape_attendue") val etapeAttendue: String? = null,
    val depassement: Boolean = false,
    @SerialName("motif_decision") val motifDecision: String? = null,
    @SerialName("date_souhaitee") val dateSouhaitee: String? = null,
    @SerialName("nb_devis") val nbDevis: Long = 0,
    @SerialName("fournisseur_suggere") val fournisseurSuggere: String? = null,
    @SerialName("lieu_livraison") val lieuLivraison: String? = null,
    val justification: String? = null,
)

@Serializable
data class LigneDemandeAchat(
    val designation: String,
    val quantite: Int,
    val unite: String = "",
    @SerialName("pu_ht_centimes") val puHtCentimes: Long = 0,
    @SerialName("total_ht_centimes") val totalHtCentimes: Long = 0,
)

@Serializable
data class ValidationAchat(val etape: String, val decision: String, val le: String, val motif: String? = null)

@Serializable
data class DisponibleCompteAchat(
    @SerialName("compte_numero") val compteNumero: String,
    @SerialName("compte_libelle") val compteLibelle: String,
    val budgete: Boolean = true,
    @SerialName("disponible_apres_centimes") val disponibleApresCentimes: Long = 0,
)

@Serializable
data class ControleAchat(
    val disponibles: List<DisponibleCompteAchat> = emptyList(),
    val depassement: Boolean = false,
    @SerialName("doublon_probable") val doublonProbable: String? = null,
    @SerialName("devis_requis") val devisRequis: Boolean = false,
    @SerialName("devis_fournis") val devisFournis: Long = 0,
    @SerialName("seuil_devis_centimes") val seuilDevisCentimes: Long = 0,
    @SerialName("niveau_requis") val niveauRequis: String = "responsable",
)

@Serializable
data class DemandeAchatDetail(
    val demande: DemandeAchat,
    val lignes: List<LigneDemandeAchat> = emptyList(),
    val validations: List<ValidationAchat> = emptyList(),
    val controles: ControleAchat = ControleAchat(),
)

/** Catégorie d'achat (porte le compte d'imputation) : le serveur en exige une, ou un compte, pour chaque ligne. */
@Serializable
data class CategorieAchat(val id: String, val code: String, val libelle: String, val actif: Boolean = true)

@Serializable
data class LigneDemandeAchatBody(
    val designation: String,
    val quantite: Int,
    @SerialName("pu_ht_centimes") val puHtCentimes: Long,
    @SerialName("categorie_code") val categorieCode: String? = null,
)

@Serializable
data class CreerDemandeAchatBody(
    val objet: String,
    @SerialName("fournisseur_suggere") val fournisseurSuggere: String? = null,
    @SerialName("lieu_livraison") val lieuLivraison: String? = null,
    val justification: String? = null,
    val lignes: List<LigneDemandeAchatBody>,
)

/** Ajout d'un article à une demande partagée d'une discipline (ou à la sienne). */
@Serializable
data class AjouterLigneAchatBody(val ligne: LigneDemandeAchatBody)

@Serializable
data class DecisionAchatBody(val motif: String? = null)

object DemandesAchat {
    val MODULE = Module("DEMANDES_ACHAT", "Demandes d'achat", 155, "valide")

    /** Demandeur, responsable de pôle ou direction : le serveur juge chaque geste. */
    val DECLARATION: DeclarationModule = declarer(MODULE, 14) { c ->
        c.profil == Profil.PERSONNEL && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    // Bornes du serveur (`comptabilite_demandes.rs`) : au-delà, le geste est refusé après la saisie.
    const val MAX_OBJET = 200
    const val MAX_FOURNISSEUR = 160
    const val MAX_LIEU = 120
    const val MAX_JUSTIFICATION = 500
    const val MAX_MOTIF = 300
    const val MAX_QUANTITE = 9999

    /** `12,5` ou `12.50` → 1250 centimes ; `null` si illisible, négatif ou à plus de deux décimales. */
    fun centimes(saisie: String): Long? {
        val t = saisie.trim().replace(',', '.').replace(" ", "")
        if (t.isEmpty() || !Regex("""\d{1,9}(\.\d{1,2})?""").matches(t)) return null
        return BigDecimal(t).setScale(2, RoundingMode.UNNECESSARY).movePointRight(2).longValueExact()
    }

    /** `1250` → « 12,50 € ». */
    fun euros(centimes: Long): String {
        val neg = centimes < 0
        val a = Math.abs(centimes)
        return (if (neg) "-" else "") + "${a / 100},%02d €".format(a % 100)
    }

    fun libelleEtat(e: String) = when (e) {
        "brouillon" -> "Brouillon"
        "soumise" -> "En attente de validation"
        "a_completer" -> "À compléter"
        "validee" -> "Validée"
        "refusee" -> "Refusée"
        "commandee" -> "Commandée"
        "close" -> "Close"
        "annulee" -> "Annulée"
        else -> e
    }

    fun libelleEtape(e: String?) = when (e) {
        "responsable" -> "responsable"
        "direction" -> "direction"
        else -> ""
    }

    fun titre(d: DemandeAchat) = "${d.numero} · ${d.objet}"

    fun detail(d: DemandeAchat): String = buildString {
        append(libelleEtat(d.etat)).append(" · ").append(euros(d.totalTtcCentimes)).append(" TTC")
        if (d.etat == "soumise" && libelleEtape(d.etapeAttendue).isNotEmpty()) append(" · chez le ").append(libelleEtape(d.etapeAttendue))
        if (d.depassement) append(" · dépasse le disponible")
    }

    /** À agir d'abord : à compléter, brouillons, puis le reste dans l'ordre du serveur (le plus récent d'abord). */
    fun ordonner(l: List<DemandeAchat>): List<DemandeAchat> =
        l.withIndex().sortedWith(compareBy({ rang(it.value.etat) }, { it.index })).map { it.value }

    private fun rang(e: String) = when (e) { "a_completer" -> 0; "brouillon" -> 1; "soumise" -> 2; else -> 3 }

    fun soumettable(d: DemandeAchat) = d.etat == "brouillon" || d.etat == "a_completer"
    fun annulable(d: DemandeAchat) = d.etat in listOf("brouillon", "a_completer", "soumise")
    fun decidable(d: DemandeAchat) = d.etat == "soumise"

    fun motifRecevable(m: String) = m.isNotBlank() && m.trim().length <= MAX_MOTIF

    /** Le motif n'est exigé qu'à l'étape de la direction, sur un dépassement ; ailleurs il est facultatif. */
    fun motifObligatoireValider(d: DemandeAchat, c: ControleAchat) = d.etapeAttendue == "direction" && (d.depassement || c.depassement)

    fun categoriesChoisissables(l: List<CategorieAchat>) = l.filter { it.actif }

    /** Avertissements du contrôle, dans l'ordre de gravité. */
    fun alertes(c: ControleAchat): List<String> = buildList {
        if (c.depassement) {
            val pires = c.disponibles.filter { it.budgete && it.disponibleApresCentimes < 0 }
            add("Dépassement du disponible" + if (pires.isEmpty()) "" else " : " + pires.joinToString(", ") { "${it.compteNumero} ${euros(it.disponibleApresCentimes)}" } + ". La direction doit motiver sa validation.")
        }
        c.doublonProbable?.let { add("Une demande récente ressemble à celle-ci : $it.") }
        if (c.devisRequis) add("Devis requis au-delà de ${euros(c.seuilDevisCentimes)} : ${c.devisFournis} fourni(s).")
        if (c.niveauRequis == "direction") add("Validation de la direction requise.")
    }

    fun corps(objet: String, designation: String, quantite: String, prixHt: String, fournisseur: String, lieu: String, justification: String, categorie: String?): CreerDemandeAchatBody? {
        val o = objet.trim()
        val q = quantite.trim().toIntOrNull()
        val p = centimes(prixHt)
        if (o.isEmpty() || o.length > MAX_OBJET || designation.isBlank() || designation.trim().length > MAX_OBJET) return null
        if (q == null || q !in 1..MAX_QUANTITE || p == null || p <= 0) return null
        if (categorie.isNullOrBlank()) return null
        if (fournisseur.trim().length > MAX_FOURNISSEUR || lieu.trim().length > MAX_LIEU || justification.trim().length > MAX_JUSTIFICATION) return null
        fun v(s: String) = s.trim().ifEmpty { null }
        return CreerDemandeAchatBody(o, v(fournisseur), v(lieu), v(justification), listOf(LigneDemandeAchatBody(designation.trim(), q, p, categorie)))
    }

    /** La ligne saisie, ou `null` tant que la saisie est incomplète. */
    fun ligne(designation: String, quantite: String, prixHt: String, categorie: String?): AjouterLigneAchatBody? {
        val d = designation.trim()
        val q = quantite.trim().toIntOrNull()
        val p = centimes(prixHt)
        if (d.isEmpty() || d.length > MAX_OBJET || q == null || q !in 1..MAX_QUANTITE || p == null || p <= 0 || categorie.isNullOrBlank()) return null
        return AjouterLigneAchatBody(LigneDemandeAchatBody(d, q, p, categorie))
    }

    fun questionSoumettre(d: DemandeAchat) = "Soumettre la demande ${d.numero} (${euros(d.totalTtcCentimes)} TTC) à validation ?"
    fun questionAnnuler(d: DemandeAchat) = "Annuler la demande ${d.numero} ?"
    fun questionValider(d: DemandeAchat) = "Valider la demande ${d.numero} (${euros(d.totalTtcCentimes)} TTC) ?"
    fun questionRefuser(d: DemandeAchat) = "Refuser la demande ${d.numero} ? Le demandeur est prévenu avec votre motif."
    fun questionRenvoyer(d: DemandeAchat) = "Renvoyer la demande ${d.numero} au demandeur pour la compléter ?"

    const val MESSAGE_COUPURE = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    const val SANS_DROIT = "Cette liste est réservée aux responsables de pôle et à la direction."

    fun intention(geste: String, id: String, motif: String? = null) = "achat-$geste:$id:${motif?.hashCode() ?: 0}"
    fun intentionCreer(b: CreerDemandeAchatBody) = "achat-creer:${b.objet}:${b.lignes.joinToString { "${it.designation}/${it.quantite}/${it.puHtCentimes}" }}"
}

private fun chemin(id: String, suite: String) = "/comptabilite/achats/demandes/${ApiClient.seg(id)}/$suite"

suspend fun ApiClient.demandesAchat(portee: String): List<DemandeAchat> =
    get("/comptabilite/achats/demandes?portee=${ApiClient.q(portee)}", ListSerializer(DemandeAchat.serializer()))

suspend fun ApiClient.categoriesAchat(): List<CategorieAchat> =
    get("/comptabilite/achats/categories", ListSerializer(CategorieAchat.serializer()))

suspend fun ApiClient.demandeAchat(id: String): DemandeAchatDetail =
    get("/comptabilite/achats/demandes/${ApiClient.seg(id)}", DemandeAchatDetail.serializer())

suspend fun ApiClient.creerDemandeAchat(corps: CreerDemandeAchatBody, cle: String? = null): DemandeAchatDetail =
    post("/comptabilite/achats/demandes", json.encodeToString(CreerDemandeAchatBody.serializer(), corps), DemandeAchatDetail.serializer(), cle = cle)

suspend fun ApiClient.soumettreDemandeAchat(id: String, cle: String? = null): DemandeAchatDetail =
    post(chemin(id, "soumettre"), "{}", DemandeAchatDetail.serializer(), cle = cle)

/** La réponse (partage de la demande) n'est pas affichée : l'écran relit le détail. */
suspend fun ApiClient.ajouterLigneAchat(id: String, corps: AjouterLigneAchatBody, cle: String? = null) {
    post(chemin(id, "lignes"), json.encodeToString(AjouterLigneAchatBody.serializer(), corps), JsonElement.serializer(), cle = cle)
}

private suspend fun ApiClient.decider(id: String, geste: String, motif: String?, cle: String?): DemandeAchatDetail =
    post(chemin(id, geste), json.encodeToString(DecisionAchatBody.serializer(), DecisionAchatBody(motif?.trim()?.ifEmpty { null })), DemandeAchatDetail.serializer(), cle = cle)

suspend fun ApiClient.validerDemandeAchat(id: String, motif: String? = null, cle: String? = null) = decider(id, "valider", motif, cle)
suspend fun ApiClient.refuserDemandeAchat(id: String, motif: String, cle: String? = null) = decider(id, "refuser", motif, cle)
suspend fun ApiClient.renvoyerDemandeAchat(id: String, motif: String, cle: String? = null) = decider(id, "renvoyer", motif, cle)
suspend fun ApiClient.annulerDemandeAchat(id: String, motif: String, cle: String? = null) = decider(id, "annuler", motif, cle)
