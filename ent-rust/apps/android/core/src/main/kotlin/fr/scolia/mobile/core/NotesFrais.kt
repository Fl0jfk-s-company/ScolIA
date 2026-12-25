package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.math.BigDecimal
import java.math.RoundingMode
import java.util.Base64

// ---------- Comptabilité (socle 48, lot CG6b) : notes de frais, photographier le ticket depuis le mobile (CG-M1) ----------
// Sources : `ent-api/src/comptabilite_notes_frais.rs`, `ent-types/src/comptabilite_notes_frais.rs`. Version « quotidienne » : un
// agent photographie son ticket, saisit une ou plusieurs dépenses et des trajets au barème kilométrique, ajoute une pièce à une note
// encore ouverte, soumet sa note et suit son état ; un valideur (`achats.valider`) ouvre le justificatif, valide, refuse ou renvoie.
// Le serveur juge tout (droits, séparation des tâches, plafonds, antivirus du fichier, barème et cumul de kilomètres : l'estimation
// affichée à la saisie n'engage rien). La comptabilisation, le règlement et le réglage du barème restent sur le web (D-003).
// Montants en centimes entiers. Lecture directe, aucune copie hors ligne.

@Serializable
data class NoteFrais(
    val id: String,
    val numero: String,
    val objet: String,
    /** `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `comptabilisee`, `payee` ou `annulee`. */
    val etat: String,
    @SerialName("total_ttc_centimes") val totalTtcCentimes: Long = 0,
    @SerialName("nb_lignes") val nbLignes: Int = 0,
    @SerialName("etape_attendue") val etapeAttendue: String? = null,
    @SerialName("motif_decision") val motifDecision: String? = null,
)

@Serializable
data class LigneNoteFrais(
    val id: String,
    @SerialName("date_depense") val dateDepense: String,
    val nature: String,
    val libelle: String,
    @SerialName("montant_ttc_centimes") val montantTtcCentimes: Long = 0,
    @SerialName("tva_bp") val tvaBp: Int = 0,
    @SerialName("compte_numero") val compteNumero: String? = null,
    val trajet: String? = null,
    @SerialName("distance_km") val distanceKm: Int? = null,
    @SerialName("cv_fiscaux") val cvFiscaux: Int? = null,
    @SerialName("justificatif_objet_id") val justificatifObjetId: String? = null,
)

@Serializable
data class DecisionNoteFrais(val etape: String = "", val decision: String = "", val motif: String? = null)

@Serializable
data class NoteFraisDetail(
    val note: NoteFrais,
    val lignes: List<LigneNoteFrais> = emptyList(),
    val decisions: List<DecisionNoteFrais> = emptyList(),
    val alertes: List<String> = emptyList(),
)

/**
 * Ligne envoyée : une dépense (montant TTC et TVA) ou un trajet `kilometrique` (trajet, distance, puissance fiscale : le montant est
 * ignoré par le serveur, le barème décide).
 */
@Serializable
data class LigneNoteFraisBody(
    @SerialName("date_depense") val dateDepense: String,
    val nature: String,
    val libelle: String,
    @SerialName("montant_ttc_centimes") val montantTtcCentimes: Long? = null,
    @SerialName("tva_bp") val tvaBp: Int? = null,
    @SerialName("compte_numero") val compteNumero: String? = null,
    val trajet: String? = null,
    @SerialName("distance_km") val distanceKm: Int? = null,
    @SerialName("cv_fiscaux") val cvFiscaux: Int? = null,
    @SerialName("justificatif_objet_id") val justificatifObjetId: String? = null,
)

@Serializable
data class CreerNoteFraisBody(val objet: String, val lignes: List<LigneNoteFraisBody>)

/** `PUT /comptabilite/notes-frais/{id}` : `lignes` présent remplace toutes les lignes (brouillon ou « à compléter », son agent). */
@Serializable
data class ModifierNoteFraisBody(val objet: String? = null, val lignes: List<LigneNoteFraisBody>? = null)

/** Indemnité d'un trajet au barème, cumul de l'agent sur l'année compris (`GET .../bareme/estimer`) : information, rien n'est engagé. */
@Serializable
data class EstimationKm(
    val annee: Int = 0,
    @SerialName("distance_km") val distanceKm: Int = 0,
    @SerialName("cv_fiscaux") val cvFiscaux: Int = 0,
    @SerialName("cumul_avant_km") val cumulAvantKm: Int = 0,
    @SerialName("indemnite_centimes") val indemniteCentimes: Long = 0,
)

@Serializable
data class DeposerJustificatifBody(val nom: String, @SerialName("contenu_base64") val contenuBase64: String)

@Serializable
data class JustificatifDepose(
    @SerialName("objet_id") val objetId: String,
    val nom: String = "",
    val mime: String = "",
    @SerialName("taille_octets") val tailleOctets: Long = 0,
)

@Serializable
data class LienJustificatif(val url: String, @SerialName("expires_at") val expiresAt: Long = 0)

@Serializable
data class DecisionNoteFraisBody(val motif: String? = null)

object NotesFrais {
    val MODULE = Module("NOTES_FRAIS", "Notes de frais", 157, "liste")

    /** Agent (dépose) ou valideur (`achats.valider`, direction) : le serveur juge chaque geste. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    const val PREFIXE_CHEMINS = "/comptabilite/notes-frais"
    const val MAX_TEXTE = 500
    const val MAX_LIBELLE = 200

    /** Octets maximaux envoyés : le serveur refuse au-delà de 10 Mio (politique de fichiers), on garde de la marge. */
    const val MAX_OCTETS = 8 * 1024 * 1024
    const val COTE_MAX_PHOTO = 2000

    /** Nature d'un trajet au barème kilométrique. */
    const val NATURE_KM = "kilometrique"
    const val MAX_LIGNES = 100
    const val MAX_KM = 5000
    const val MAX_CV = 50

    /** Natures de dépense connues du serveur (le trajet kilométrique a sa propre saisie : [NATURE_KM]). */
    val NATURES: List<Pair<String, String>> = listOf(
        "repas" to "Repas",
        "transport" to "Transport",
        "hebergement" to "Hébergement",
        "peage_parking" to "Péage, parking",
        "fournitures" to "Fournitures",
        "autre" to "Autre",
    )

    /** `12,5` ou `12.50` → 1250 centimes ; `null` si illisible, nul, négatif ou à plus de deux décimales. */
    fun centimes(saisie: String): Long? {
        val t = saisie.trim().replace(',', '.').replace(" ", "")
        if (t.isEmpty() || !Regex("""\d{1,9}(\.\d{1,2})?""").matches(t)) return null
        return BigDecimal(t).setScale(2, RoundingMode.UNNECESSARY).movePointRight(2).longValueExact().takeIf { it > 0 }
    }

    /** `1250` → « 12,50 € ». */
    fun euros(centimes: Long): String {
        val a = Math.abs(centimes)
        return (if (centimes < 0) "-" else "") + "${a / 100},%02d €".format(a % 100)
    }

    /** Taux de TVA saisi en pour cent (`20`, `5,5`) → points de base ; `null` si illisible. Vide : 0. */
    fun tvaBp(saisie: String): Int? {
        val t = saisie.trim().replace(',', '.')
        if (t.isEmpty()) return 0
        if (!Regex("""\d{1,2}(\.\d{1,2})?""").matches(t)) return null
        return BigDecimal(t).movePointRight(2).setScale(0, RoundingMode.HALF_UP).toInt().takeIf { it <= 10_000 }
    }

    fun libelleEtat(e: String) = when (e) {
        "brouillon" -> "Brouillon"
        "soumise" -> "En attente de validation"
        "a_completer" -> "À compléter"
        "validee" -> "Validée"
        "refusee" -> "Refusée"
        "comptabilisee" -> "Comptabilisée"
        "payee" -> "Remboursée"
        "annulee" -> "Annulée"
        else -> e
    }

    fun libelleNature(n: String) = NATURES.firstOrNull { it.first == n }?.second ?: if (n == NATURE_KM) "Trajet" else n

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun titre(n: NoteFrais) = "${n.numero} · ${n.objet}"

    fun detail(n: NoteFrais): String = buildString {
        append(libelleEtat(n.etat)).append(" · ").append(euros(n.totalTtcCentimes)).append(" TTC")
        if (n.etat == "soumise" && n.etapeAttendue == "direction") append(" · chez la direction")
    }

    fun ligne(l: LigneNoteFrais): String {
        val km = l.nature == NATURE_KM
        val base = "${jour(l.dateDepense)} · ${libelleNature(l.nature)} · ${l.libelle}" +
            if (km && l.distanceKm != null) " · ${l.trajet ?: "trajet"}, ${l.distanceKm} km, ${l.cvFiscaux ?: "?"} CV" else ""
        // Un trajet n'a pas de ticket : le barème le justifie.
        return "$base · ${euros(l.montantTtcCentimes)}" + if (km) "" else if (l.justificatifObjetId != null) " · justificatif joint" else " · justificatif manquant"
    }

    /** À agir d'abord : à compléter, brouillons, puis le reste dans l'ordre du serveur (le plus récent d'abord). */
    fun ordonner(l: List<NoteFrais>): List<NoteFrais> =
        l.withIndex().sortedWith(compareBy({ rang(it.value.etat) }, { it.index })).map { it.value }

    private fun rang(e: String) = when (e) { "a_completer" -> 0; "brouillon" -> 1; "soumise" -> 2; else -> 3 }

    fun soumettable(n: NoteFrais) = n.etat == "brouillon" || n.etat == "a_completer"
    fun annulable(n: NoteFrais) = n.etat in listOf("brouillon", "a_completer", "soumise")
    fun decidable(n: NoteFrais) = n.etat == "soumise"

    /** Tous les justificatifs sont joints : sinon le serveur refuse la soumission (on le dit avant). */
    fun justificatifsComplets(d: NoteFraisDetail) = d.lignes.all { it.nature == NATURE_KM || it.justificatifObjetId != null }

    fun motifRecevable(m: String) = m.isNotBlank() && m.trim().length <= MAX_TEXTE

    /**
     * Note d'une dépense. `null` si la saisie est incohérente : le bouton reste alors inactif. Le justificatif (identifiant rendu par
     * le serveur au dépôt de la photo) est obligatoire ici : une dépense sans ticket ne se soumettrait pas.
     */
    fun corps(objet: String, date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String): CreerNoteFraisBody? =
        ligneDepense(date, nature, libelle, montantTtc, tva, justificatifId, aujourdhui)?.let { note(objet, listOf(it)) }

    private fun dateRecevable(date: String, aujourdhui: String) = Regex("""\d{4}-\d{2}-\d{2}""").matches(date) && date <= aujourdhui

    /** Une dépense saisie → ligne à envoyer, ou `null` si la saisie est incohérente (le bouton « Ajouter » reste inactif). */
    fun ligneDepense(date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String): LigneNoteFraisBody? {
        val l = libelle.trim()
        val m = centimes(montantTtc)
        val t = tvaBp(tva)
        if (l.isEmpty() || l.length > MAX_LIBELLE || m == null || t == null || NATURES.none { it.first == nature }) return null
        if (!dateRecevable(date, aujourdhui) || justificatifId.isNullOrBlank()) return null
        return LigneNoteFraisBody(date, nature, l, m, t, justificatifObjetId = justificatifId)
    }

    /** Un trajet saisi → ligne à envoyer. Distance de 1 à 5000 km, puissance fiscale de 1 à 50 CV ; le barème calcule l'indemnité. */
    fun ligneTrajet(date: String, libelle: String, trajet: String, distanceKm: String, cvFiscaux: String, aujourdhui: String): LigneNoteFraisBody? {
        val l = libelle.trim()
        val t = trajet.trim()
        val d = entierBorne(distanceKm, 1, MAX_KM)
        val cv = entierBorne(cvFiscaux, 1, MAX_CV)
        if (l.isEmpty() || l.length > MAX_LIBELLE || t.isEmpty() || t.length > MAX_LIBELLE || d == null || cv == null) return null
        if (!dateRecevable(date, aujourdhui)) return null
        return LigneNoteFraisBody(date, NATURE_KM, l, trajet = t, distanceKm = d, cvFiscaux = cv)
    }

    private fun entierBorne(saisie: String, min: Int, max: Int): Int? = saisie.trim().takeIf { Regex("""\d{1,5}""").matches(it) }?.toInt()?.takeIf { it in min..max }

    /** Note de une ou plusieurs lignes (dépenses et trajets mêlés). */
    fun note(objet: String, lignes: List<LigneNoteFraisBody>): CreerNoteFraisBody? {
        val o = objet.trim()
        if (o.isEmpty() || o.length > MAX_LIBELLE || lignes.isEmpty() || lignes.size > MAX_LIGNES) return null
        return CreerNoteFraisBody(o, lignes)
    }

    /** Résumé d'une ligne en attente d'envoi (avant confirmation). */
    fun resume(l: LigneNoteFraisBody): String =
        if (l.nature == NATURE_KM) "${jour(l.dateDepense)} · Trajet · ${l.libelle} · ${l.distanceKm} km, ${l.cvFiscaux} CV (indemnité calculée par le barème)"
        else "${jour(l.dateDepense)} · ${libelleNature(l.nature)} · ${l.libelle} · ${euros(l.montantTtcCentimes ?: 0)}"

    /** Montant TTC des dépenses en attente (hors trajets, que le barème chiffre). */
    fun totalDepenses(lignes: List<LigneNoteFraisBody>): Long = lignes.filter { it.nature != NATURE_KM }.sumOf { it.montantTtcCentimes ?: 0 }

    /**
     * Lignes d'une note existante renvoyées telles quelles : `PUT` remplace toutes les lignes. Un trajet repart sans montant (le barème
     * le recalcule, cumul compris) ; une dépense garde son montant, sa TVA, son compte et sa pièce.
     */
    fun lignesEnCorps(lignes: List<LigneNoteFrais>): List<LigneNoteFraisBody> = lignes.map { l ->
        if (l.nature == NATURE_KM) LigneNoteFraisBody(l.dateDepense, l.nature, l.libelle, compteNumero = l.compteNumero, trajet = l.trajet, distanceKm = l.distanceKm, cvFiscaux = l.cvFiscaux)
        else LigneNoteFraisBody(l.dateDepense, l.nature, l.libelle, l.montantTtcCentimes, l.tvaBp, l.compteNumero, justificatifObjetId = l.justificatifObjetId)
    }

    /** Note ouverte : une dépense ou un trajet s'y ajoute, une pièce s'y joint (son agent, brouillon ou « à compléter »). */
    fun modifiable(n: NoteFrais) = soumettable(n)

    /** Une pièce se joint à une dépense (pas à un trajet) encore sans justificatif. */
    fun piecePossible(n: NoteFrais, l: LigneNoteFrais) = modifiable(n) && l.nature != NATURE_KM && l.justificatifObjetId == null

    /** Lignes de la note avec le justificatif [objetId] posé sur la ligne [ligneId] ; les autres lignes ne changent pas. */
    fun avecPiece(lignes: List<LigneNoteFrais>, ligneId: String, objetId: String): List<LigneNoteFraisBody> =
        lignesEnCorps(lignes).mapIndexed { i, b -> if (lignes[i].id == ligneId) b.copy(justificatifObjetId = objetId) else b }

    /** Lignes de la note suivies de la ligne neuve (ajout d'une dépense ou d'un trajet à une note ouverte). */
    fun avecLigne(lignes: List<LigneNoteFrais>, neuve: LigneNoteFraisBody): List<LigneNoteFraisBody>? =
        (lignesEnCorps(lignes) + neuve).takeIf { it.size <= MAX_LIGNES }

    /** Nom de fichier propre à l'envoi (le serveur n'en garde que la base, mais on n'envoie pas de chemin). */
    fun nomJustificatif(horodatage: String, extension: String) = "ticket-$horodatage.${extension.lowercase().filter { it.isLetterOrDigit() }.ifEmpty { "jpg" }}"

    /** Le fichier tient-il dans la limite d'envoi ? */
    fun envoyable(octets: Int) = octets in 1..MAX_OCTETS

    /** Dimensions après réduction : le grand côté ne dépasse pas [COTE_MAX_PHOTO] ; jamais d'agrandissement. */
    fun dimensionsReduites(largeur: Int, hauteur: Int): Pair<Int, Int> {
        val grand = maxOf(largeur, hauteur)
        if (grand <= COTE_MAX_PHOTO || largeur <= 0 || hauteur <= 0) return largeur to hauteur
        val f = COTE_MAX_PHOTO.toDouble() / grand
        return maxOf(1, Math.round(largeur * f).toInt()) to maxOf(1, Math.round(hauteur * f).toInt())
    }

    /** Adresse à ouvrir : le serveur peut rendre un chemin relatif à l'hôte de l'appli. */
    fun adresseAbsolue(base: String, url: String): String =
        if (url.startsWith("http://") || url.startsWith("https://")) url else base.trimEnd('/') + "/" + url.trimStart('/')

    fun questionSoumettre(n: NoteFrais) = "Soumettre la note ${n.numero} (${euros(n.totalTtcCentimes)} TTC) à validation ?"
    fun questionAnnuler(n: NoteFrais) = "Annuler la note ${n.numero} ?"
    fun questionValider(n: NoteFrais) = "Valider la note ${n.numero} (${euros(n.totalTtcCentimes)} TTC) ?"
    fun questionRefuser(n: NoteFrais) = "Refuser la note ${n.numero} ? L'agent est prévenu avec votre motif."
    fun questionRenvoyer(n: NoteFrais) = "Renvoyer la note ${n.numero} à l'agent pour la compléter ?"

    const val MESSAGE_COUPURE = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    const val MESSAGE_PHOTO_ILLISIBLE = "Cette photo n'a pas pu être lue. Reprenez-la ou choisissez un autre fichier."
    const val MESSAGE_TROP_LOURD = "Ce fichier est trop lourd. Reprenez la photo ou choisissez un fichier plus léger."

    fun intention(geste: String, id: String, motif: String? = null) = "ndf-$geste:$id:${motif?.hashCode() ?: 0}"
    fun intentionCreer(b: CreerNoteFraisBody) = "ndf-creer:${b.objet}:${b.lignes.joinToString { "${it.libelle}/${it.montantTtcCentimes}/${it.distanceKm}/${it.justificatifObjetId}" }}"
    fun intentionModifier(id: String, lignes: List<LigneNoteFraisBody>) =
        "ndf-modifier:$id:${lignes.joinToString { "${it.libelle}/${it.montantTtcCentimes}/${it.distanceKm}/${it.justificatifObjetId}" }}"
    fun intentionDeposer(nom: String, taille: Int) = "ndf-justificatif:$nom:$taille"
}

private fun cheminNdf(id: String, suite: String) = "/comptabilite/notes-frais/${ApiClient.seg(id)}/$suite"

suspend fun ApiClient.notesFrais(portee: String): List<NoteFrais> =
    get("/comptabilite/notes-frais?portee=${ApiClient.q(portee)}", ListSerializer(NoteFrais.serializer()))

suspend fun ApiClient.noteFrais(id: String): NoteFraisDetail =
    get("/comptabilite/notes-frais/${ApiClient.seg(id)}", NoteFraisDetail.serializer())

suspend fun ApiClient.deposerJustificatif(nom: String, octets: ByteArray, cle: String? = null): JustificatifDepose =
    post(
        "/comptabilite/notes-frais/justificatifs",
        json.encodeToString(DeposerJustificatifBody.serializer(), DeposerJustificatifBody(nom, Base64.getEncoder().encodeToString(octets))),
        JustificatifDepose.serializer(),
        cle = cle,
    )

suspend fun ApiClient.creerNoteFrais(corps: CreerNoteFraisBody, cle: String? = null): NoteFraisDetail =
    post("/comptabilite/notes-frais", json.encodeToString(CreerNoteFraisBody.serializer(), corps), NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.soumettreNoteFrais(id: String, cle: String? = null): NoteFraisDetail =
    post(cheminNdf(id, "soumettre"), "{}", NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.validerNoteFrais(id: String, cle: String? = null): NoteFraisDetail =
    post(cheminNdf(id, "valider"), "{}", NoteFraisDetail.serializer(), cle = cle)

private suspend fun ApiClient.deciderNote(id: String, geste: String, motif: String, cle: String?): NoteFraisDetail =
    post(cheminNdf(id, geste), json.encodeToString(DecisionNoteFraisBody.serializer(), DecisionNoteFraisBody(motif.trim().ifEmpty { null })), NoteFraisDetail.serializer(), cle = cle)

suspend fun ApiClient.refuserNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "refuser", motif, cle)
suspend fun ApiClient.renvoyerNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "renvoyer", motif, cle)
suspend fun ApiClient.annulerNoteFrais(id: String, motif: String, cle: String? = null) = deciderNote(id, "annuler", motif, cle)

suspend fun ApiClient.lienJustificatif(noteId: String, ligneId: String): LienJustificatif =
    get("/comptabilite/notes-frais/${ApiClient.seg(noteId)}/lignes/${ApiClient.seg(ligneId)}/justificatif/lien", LienJustificatif.serializer())

suspend fun ApiClient.modifierNoteFrais(id: String, lignes: List<LigneNoteFraisBody>, cle: String? = null): NoteFraisDetail =
    put(
        "/comptabilite/notes-frais/${ApiClient.seg(id)}",
        json.encodeToString(ModifierNoteFraisBody.serializer(), ModifierNoteFraisBody(lignes = lignes)),
        NoteFraisDetail.serializer(),
        cle = cle,
    )

/** Indemnité d'un trajet au barème de l'année de [date] (jour du serveur si vide), cumul de l'agent compris. */
suspend fun ApiClient.estimerKm(date: String, distanceKm: Int, cvFiscaux: Int): EstimationKm =
    get("/comptabilite/notes-frais/bareme/estimer?date=${ApiClient.q(date)}&distance_km=$distanceKm&cv_fiscaux=$cvFiscaux", EstimationKm.serializer())
