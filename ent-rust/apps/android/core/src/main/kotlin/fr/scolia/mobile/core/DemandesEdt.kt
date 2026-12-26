package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Demandes d'emploi du temps des professeurs (socle 10, lot T13 ; EDT-180 à EDT-185) ----------
// Sources : `ent-api/src/edt_t13.rs` (routes `/edt/demandes*`), `ent-db/src/edt_demandes.rs` (`Demande`, `CmdDecision`,
// `ResultatDemande`), web `modules/edt_demandes/modele.rs` (libellés repris à l'identique). Deux usages : le professeur suit ses
// demandes, retire celle qui n'est pas décidée et répond à l'échange qu'un collègue lui propose ; l'adjoint (droit
// `edt.demande_traiter`) accepte ou refuse (motif obligatoire) la file. Le serveur refait tous les contrôles (conflits de salle,
// de professeur, de classe) à l'acceptation et dit si la modification est appliquée. Le dépôt d'une demande (choix de la séance)
// et le réglage « salle automatique » restent sur le web. Jamais en cache hors ligne.

@Serializable
data class DemandeEdt(
    val id: String,
    val nature: String,
    @SerialName("demandeur_user_id") val demandeurUserId: String,
    @SerialName("nouveau_jour") val nouveauJour: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    @SerialName("collegue_user_id") val collegueUserId: String? = null,
    @SerialName("collegue_accepte") val collegueAccepte: Boolean? = null,
    val raison: String? = null,
    val etat: String,
    @SerialName("decision_motif") val decisionMotif: String? = null,
    val auto: Boolean = false,
    @SerialName("cree_le") val creeLe: String = "",
    /** Lignes en clair du serveur : qui demande, quelle séance, quelle salle. */
    val precisions: List<String> = emptyList(),
)

@Serializable
data class ConflitDemandeEdt(
    val code: String,
    val dur: Boolean = false,
    val nombre: Long = 1,
)

@Serializable
data class ResultatDemandeEdt(
    val demande: DemandeEdt,
    val appliquee: Boolean = false,
    val conflits: List<ConflitDemandeEdt> = emptyList(),
)

@Serializable
data class DecisionDemandeEdtCorps(val accepte: Boolean, val motif: String? = null)

@Serializable
data class ReponseEchangeEdtCorps(val accepte: Boolean)

object DemandesEdt {
    val MODULE = Module("DEMANDES_EDT", "Demandes d'emploi du temps", 280, "calendrier")

    /** Droits du serveur : `edt.demande_faire` (le professeur) ou `edt.demande_traiter` (l'adjoint). Affichage seulement. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("edt.demande_faire") || c.a("edt.demande_traiter"))
    }

    const val MOTIF_MAX = 300
    const val FAMILLE_INTENTION = "edt-demande:"
    const val AUCUNE = "Aucune demande."
    const val RIEN_A_TRAITER = "Aucune demande n'attend votre décision."
    const val MOTIF_REQUIS = "Indiquez le motif du refus : le professeur le recevra."
    const val RETIREE = "Demande retirée."
    const val REPONSE_ENVOYEE = "Votre réponse est enregistrée."
    const val REFUS = "Cette demande n'est plus à traiter ou vous n'avez pas le droit de la traiter."
    const val ECHANGE_A_FAIRE = "Échange accepté : les deux séances restent à déplacer dans l'emploi du temps, sur le web."
    const val DEPOT_WEB = "Pour déposer une demande (choix de la séance), utilisez l'emploi du temps sur le web."

    fun libelleNature(n: String) = when (n) {
        "deplacement" -> "Déplacement d'une séance"
        "echange" -> "Échange de séance avec un collègue"
        "salle" -> "Changement de salle"
        "rattrapage" -> "Séance de rattrapage"
        else -> "Demande"
    }

    fun libelleEtat(e: String) = when (e) {
        "en_attente_collegue" -> "En attente du collègue"
        "en_attente_adjoint" -> "En attente de l'adjoint"
        "acceptee" -> "Acceptée"
        "refusee" -> "Refusée"
        "annulee" -> "Retirée"
        else -> "État inconnu"
    }

    private fun enAttente(d: DemandeEdt) = d.etat == "en_attente_collegue" || d.etat == "en_attente_adjoint"

    /** « 2027-01-12 » → « 12/01/2027 » ; un format inattendu est rendu tel quel. */
    fun dateFr(iso: String): String {
        val j = iso.take(10).split("-")
        return if (j.size == 3 && j[0].length == 4) "${j[2]}/${j[1]}/${j[0]}" else iso
    }

    /** « 10:00:00 » → « 10:00 ». */
    fun heureCourte(h: String): String = h.take(5)

    /** Une phrase qui dit ce qui est demandé (jamais d'identifiant brut affiché). */
    fun resume(d: DemandeEdt): String {
        val horaire = if (d.heureDebut != null && d.heureFin != null) " de ${heureCourte(d.heureDebut)} à ${heureCourte(d.heureFin)}" else ""
        return when (d.nature) {
            "deplacement", "rattrapage" ->
                if (d.nouveauJour != null) "${libelleNature(d.nature)} : le ${dateFr(d.nouveauJour)}$horaire" else libelleNature(d.nature)
            "salle" -> "Changement de salle pour une séance"
            "echange" -> "Échange d'une séance avec celle d'un collègue"
            else -> libelleNature(d.nature)
        }
    }

    /** Le demandeur peut retirer sa demande tant qu'elle n'est pas décidée. */
    fun peutAnnuler(d: DemandeEdt, moi: String) = d.demandeurUserId == moi && enAttente(d)

    /** Le collègue peut répondre à l'échange qu'on lui propose. */
    fun peutRepondre(d: DemandeEdt, moi: String) = d.etat == "en_attente_collegue" && d.collegueUserId == moi

    /** Ce que le professeur doit faire en premier : les échanges qu'on lui propose, puis ses demandes en attente, puis le reste. */
    fun trier(l: List<DemandeEdt>, moi: String): List<DemandeEdt> {
        fun rang(d: DemandeEdt) = if (peutRepondre(d, moi)) 0 else if (enAttente(d)) 1 else 2
        return l.sortedWith(compareBy<DemandeEdt> { rang(it) }.thenByDescending { it.creeLe })
    }

    fun libelleConflit(c: ConflitDemandeEdt): String {
        val base = when (c.code) {
            "lieu_occupe" -> "la salle est déjà occupée"
            "intervenant_occupe" -> "le professeur a déjà un cours à ce moment"
            "public_occupe" -> "la classe ou le groupe a déjà un cours à ce moment"
            "lieu_ferme", "lieu_indisponible" -> "la salle est fermée ou indisponible"
            "capacite" -> "la salle est trop petite"
            else -> "un contrôle de l'emploi du temps n'est pas satisfait"
        }
        val gravite = if (c.dur) "Bloquant" else "À vérifier"
        return if (c.nombre > 1) "$gravite : $base (${c.nombre} fois)" else "$gravite : $base"
    }

    /** Message après une décision de l'adjoint : appliquée, ou laissée en attente à cause des conflits. */
    fun libelleDecision(r: ResultatDemandeEdt): String = when {
        r.demande.etat == "refusee" -> "Demande refusée : le professeur reçoit votre motif."
        r.appliquee -> "Demande acceptée : l'emploi du temps est mis à jour."
        r.demande.nature == "echange" && r.demande.etat == "acceptee" -> ECHANGE_A_FAIRE
        r.conflits.isNotEmpty() -> "Demande non appliquée : elle reste en attente."
        else -> "Décision enregistrée."
    }

    /** Un refus exige un motif (le serveur le contrôle aussi) ; rend le motif nettoyé ou l'erreur à afficher. */
    fun motifRefus(saisi: String): Pair<String?, String?> {
        val m = saisi.replace("\r\n", "\n").trim()
        return when {
            m.isEmpty() -> null to MOTIF_REQUIS
            m.length > MOTIF_MAX -> null to "Le motif ne peut pas dépasser $MOTIF_MAX caractères."
            else -> m to null
        }
    }

    fun intentionDecision(id: String, accepte: Boolean, motif: String?) = "edt-demande:decision:$id:$accepte\u001F${motif.orEmpty()}"
    fun intentionAnnuler(id: String) = "edt-demande:annuler:$id"
    fun intentionEchange(id: String, accepte: Boolean) = "edt-demande:echange:$id:$accepte"
}

suspend fun ApiClient.mesDemandesEdt(): List<DemandeEdt> =
    get("/edt/demandes", ListSerializer(DemandeEdt.serializer()))

/** La file de l'adjoint ; `etat` absent : celui que choisit le serveur (en attente de l'adjoint). */
suspend fun ApiClient.fileDemandesEdt(): List<DemandeEdt> =
    get("/edt/demandes/file", ListSerializer(DemandeEdt.serializer()))

suspend fun ApiClient.annulerDemandeEdt(id: String, cle: String? = null): DemandeEdt =
    post("/edt/demandes/${ApiClient.seg(id)}/annuler", "{}", DemandeEdt.serializer(), cle = cle)

suspend fun ApiClient.repondreEchangeEdt(id: String, accepte: Boolean, cle: String? = null): DemandeEdt =
    post("/edt/demandes/${ApiClient.seg(id)}/echange", json.encodeToString(ReponseEchangeEdtCorps.serializer(), ReponseEchangeEdtCorps(accepte)), DemandeEdt.serializer(), cle = cle)

suspend fun ApiClient.deciderDemandeEdt(id: String, accepte: Boolean, motif: String? = null, cle: String? = null): ResultatDemandeEdt =
    post("/edt/demandes/${ApiClient.seg(id)}/decision", json.encodeToString(DecisionDemandeEdtCorps.serializer(), DecisionDemandeEdtCorps(accepte, motif)), ResultatDemandeEdt.serializer(), cle = cle)
