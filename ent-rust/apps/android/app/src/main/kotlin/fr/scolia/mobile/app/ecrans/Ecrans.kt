package fr.scolia.mobile.app.ecrans

import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.ChoixEnfant
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.app.ui.note
import fr.scolia.mobile.core.InformationsDuJour
import fr.scolia.mobile.core.filAnnonces
import fr.scolia.mobile.core.informationsDuJour
import fr.scolia.mobile.core.ligneAnniversaires
import fr.scolia.mobile.core.Absence
import androidx.compose.runtime.LaunchedEffect
import fr.scolia.mobile.core.Appel
import fr.scolia.mobile.core.AppelHorsLigne
import fr.scolia.mobile.core.ExclusionRepli
import androidx.compose.ui.platform.testTag
import fr.scolia.mobile.core.envoyerLotAppel
import fr.scolia.mobile.core.CorrectionAppel
import fr.scolia.mobile.core.CorrectionLigneBody
import fr.scolia.mobile.core.appelDetail
import fr.scolia.mobile.core.corrigerLigne
import fr.scolia.mobile.core.pointerRetard
import fr.scolia.mobile.core.Chemins
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatAppel
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Module
import fr.scolia.mobile.core.Portail
import fr.scolia.mobile.core.Profil
import kotlinx.coroutines.launch
import java.time.LocalDate

private fun aujourdHui(): String = LocalDate.now().toString()
private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Contenu d'un module : reçoit le modèle, la connexion et l'ouverture d'un autre module. */
typealias ContenuModule = @Composable (AppModele, EtatConnexion.Connecte, (Module) -> Unit) -> Unit

/** Écran d'un module, déclaré dans le fichier du module et enregistré dans [RegistreEcrans]. */
class EcranDeclare(val module: Module, val contenu: ContenuModule)

@Composable
fun EcranModule(module: Module, modele: AppModele, c: EtatConnexion.Connecte, ouvrir: (Module) -> Unit) {
    RegistreEcrans.pour(module)?.contenu?.invoke(modele, c, ouvrir)
}

/** Écrans des modules d'origine. Les nouveaux modules déclarent le leur dans leur propre fichier. */
val ecransHistoriques: List<EcranDeclare> = listOf(
    EcranDeclare(Module.ACCUEIL) { m, c, ouvrir -> Accueil(m, c, ouvrir) },
    EcranDeclare(Module.APPEL) { m, c, _ ->
        EcranAppel(m, c.espace.observe, c.espace.punit, c.espace.incident, c.espace.contient(fr.scolia.mobile.core.MODULE_SUIVI_PERSONNEL))
    },
    EcranDeclare(Module.VIE_SCOLAIRE) { m, c, _ -> EcranVieScolaireJour(m, c.me.userId) },
    EcranDeclare(Module.ABSENCES) { m, _, _ -> EcranAbsences(m) },
    EcranDeclare(Module.NOTES) { m, c, _ -> EcranNotes(m, c) },
    EcranDeclare(Module.AGENDA) { m, c, _ -> EcranAgenda(m, c) },
    EcranDeclare(Module.SAISIE_NOTES) { m, _, _ -> EcranSaisieNotes(m) },
    EcranDeclare(Module.EDT) { m, c, _ -> EcranEdt(m, c) },
    EcranDeclare(Module.MESSAGERIE) { m, c, _ -> EcranMessagerie(m, c.espace.profil, c.me.eleveId) },
    EcranDeclare(Module.SIGNALER) { m, _, _ -> EcranSignaler(m) },
    EcranDeclare(Module.MATERIEL) { m, _, _ -> EcranMateriel(m) },
    EcranDeclare(fr.scolia.mobile.core.Astreinte.MODULE) { m, _, _ -> EcranAstreinte(m) },
    EcranDeclare(fr.scolia.mobile.core.MaterielCles.MODULE) { m, _, _ -> EcranMesCles(m) },
    EcranDeclare(fr.scolia.mobile.core.MonMateriel.MODULE) { m, _, _ -> EcranMonMateriel(m) },
    EcranDeclare(fr.scolia.mobile.core.Invitations.MODULE) { m, _, _ -> EcranInvitations(m) },
    EcranDeclare(fr.scolia.mobile.core.Partenariats.MODULE) { m, _, _ -> EcranPartenariats(m) },
    EcranDeclare(Module.FORMULAIRES) { m, _, _ -> EcranFormulaires(m) },
    EcranDeclare(Module.AUTORISATIONS) { m, _, _ -> EcranAutorisations(m) },
    EcranDeclare(Module.AESH) { m, _, _ -> EcranMesAccompagnes(m) },
    EcranDeclare(Module.MES_AMENAGEMENTS) { m, c, _ -> EcranMesAmenagements(m, c) },
    EcranDeclare(Module.ELEVES_AMENAGES) { m, _, _ -> EcranElevesAmenages(m) },
    EcranDeclare(Module.MES_CONVOCATIONS) { m, _, _ -> EcranMesConvocations(m) },
    EcranDeclare(Module.ELEVES) { m, _, _ -> EcranEleves(m) },
    EcranDeclare(Module.MES_CLASSES) { m, _, _ -> EcranMesClasses(m) },
    EcranDeclare(Module.PROFIL) { m, c, _ -> EcranProfil(m, c) },
)

// ---------- Accueil ----------

@Composable
private fun Accueil(modele: AppModele, c: EtatConnexion.Connecte, ouvrir: (Module) -> Unit) {
    val lecteur = modele.lecteur!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // Une alerte en cours passe avant tout.
        BandeauAlerteEnCours(modele)
        Titre(Portail.traduire(modele.dictionnaire, "Bonjour"))
        SectionAujourdhui(modele)
        val raccourcis = c.espace.modules.filter { it != Module.ACCUEIL && it != Module.PROFIL }.take(4)
        raccourcis.chunked(2).forEach { paire ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                paire.forEach { m ->
                    Card(Modifier.weight(1f).heightIn(min = 72.dp).clickable(role = Role.Button) { ouvrir(m) }) {
                        Text(Portail.traduire(modele.dictionnaire, m.titre), Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
                    }
                }
            }
        }
        if (c.espace.profil == Profil.PERSONNEL) {
            Chargeur("anniversaires-${aujourdHui()}", modele::sessionPerdue, { direct(modele.client!!.ligneAnniversaires()) }) { l, _ ->
                if (l.isNotEmpty()) Text(l)
            }
        }
        if (c.espace.enseigne) {
            Titre("Mes cours du jour")
            Chargeur(aujourdHui(), modele::sessionPerdue, { lecteur.lire(Chemins.mesCreneaux(aujourdHui()), Chemins.listeCreneaux) }) { cr, _ ->
                if (cr.isEmpty()) Text("Aucun cours aujourd'hui.")
                cr.sortedBy { it.heureDebut }.forEach { Ligne("${it.heureDebut.take(5)} · ${it.classe}", it.matiereLibelle, it.salle) }
            }
        }
        // ANN-199 : la journée de l'enfant ou de l'élève.
        when (c.espace.profil) {
            Profil.ELEVE -> JourDe(modele, null)
            Profil.FAMILLE -> AvecEnfants(modele, "annonces") { e -> JourDe(modele, e.id) }
            Profil.PERSONNEL -> {}
        }
        Titre("Annonces")
        // AN1 : une seule liste pour tous les profils (ce qui est adressé à la personne, anciennes annonces comprises).
        Chargeur("annonces", modele::sessionPerdue, { direct(modele.client!!.filAnnonces()) }) { a, _ ->
            if (a.isEmpty()) Text("Aucune annonce.")
            fr.scolia.mobile.core.Annonces.ordonner(a).take(5).forEach { Ligne(it.titre, it.corps.take(140)) }
        }
    }
}

@Composable
private fun JourDe(modele: AppModele, eleveId: String?) {
    // Une indisponibilité ne masque jamais le reste de l'accueil : la section reste alors absente.
    Chargeur("jour-$eleveId", modele::sessionPerdue, {
        direct(runCatching { modele.client!!.informationsDuJour(eleveId) }.getOrDefault(InformationsDuJour()))
    }) { i, _ ->
        i.coursAnnules.forEach { Text(it) }
        if (i.menus.isNotEmpty()) Text("Au menu : ${i.menus.joinToString(" · ")}")
    }
}

// ---------- Appel (professeur) ----------

@Composable
private fun EcranAppel(modele: AppModele, observe: Boolean, punit: Boolean = false, incident: Boolean = false, signale: Boolean = false) {
    val client = modele.client!!
    var appel by remember { mutableStateOf<Appel?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    // AS10 : nombre de gestes gardés sur le téléphone (journal chiffré), et dernier bilan d'envoi.
    var enAttente by remember { mutableStateOf(modele.journalAppel.nbEnAttente()) }
    var bilan by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    // Retard à préciser, ou ligne d'un appel validé à corriger : la saisie attend dans un dialogue.
    var retardDe by remember { mutableStateOf<String?>(null) }
    var corrige by remember { mutableStateOf<Pair<String, EtatAppel>?>(null) }
    fun majLigne(eleveId: String, etat: String) {
        appel = appel?.let { cur -> cur.copy(lignes = cur.lignes.map { if (it.eleveId == eleveId) it.copy(etat = etat) else it }) }
    }
    fun noterLocalement(appelId: String, eleveId: String, etat: EtatAppel, minutes: Int? = null) {
        modele.journalAppel.noter(appelId, eleveId, etat.code, null, minutes = minutes)
        modele.enregistrerJournalAppel()
        enAttente = modele.journalAppel.nbEnAttente()
        appel = appel?.let { cur -> cur.copy(lignes = cur.lignes.map { if (it.eleveId == eleveId) it.copy(etat = etat.code) else it }) }
    }
    /** Envoie le lot ; sans réseau, les gestes restent au téléphone (rejeu sans doublon côté serveur). */
    fun avecGestes(a: Appel): Appel {
        val dernier = modele.journalAppel.enAttente(a.id).associate { it.eleveId to it.etat }
        return a.copy(lignes = a.lignes.map { l -> dernier[l.eleveId]?.let { l.copy(etat = it) } ?: l })
    }
    suspend fun envoyerLot(demande: String, valider: Boolean) {
        var appelId = demande
        if (valider) modele.journalAppel.demanderValidation(appelId)
        try {
            val local = appel?.takeIf { it.id == demande && AppelHorsLigne.estLocal(demande) }
            if (local != null) {
                val creneau = local.creneauId ?: return
                val ouvert = modele.cles.executer("ouvrir:$creneau:${local.jour}") { k -> modele.client!!.ouvrirAppel(creneau, local.jour, k) }
                modele.journalAppel.renommer(demande, ouvert.id)
                appelId = ouvert.id
                appel = avecGestes(ouvert)
            }
            val corps = modele.journalAppel.corps(appelId) ?: return
            val r = modele.client!!.envoyerLotAppel(appelId, corps)
            bilan = AppelHorsLigne.libelleBilan(modele.journalAppel.appliquerReponse(appelId, r))
            if (r.valide) appel = appel?.copy(statut = "clos")
        } catch (e: ErreurApi.HorsLigne) {
            bilan = if (modele.journalAppel.validationDemandee(appelId)) AppelHorsLigne.MESSAGE_VALIDATION_DIFFEREE else AppelHorsLigne.MESSAGE_COUPURE
        } finally {
            modele.enregistrerJournalAppel()
            enAttente = modele.journalAppel.nbEnAttente()
        }
    }
    fun lancer(bloc: suspend () -> Unit) = portee.launch {
        erreur = null
        try {
            bloc()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: Exception) {
            erreur = e.message
        }
    }

    // Exclusion non transmise : le rappel reste affiché tant que le professeur n'a pas réessayé ou prévenu la vie scolaire.
    modele.exclusionsNonTransmises.toMap().forEach { (eleveId, nom) ->
        Text(ExclusionRepli.banniere(nom), color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("exclusion-non-transmise"))
        TextButton(onClick = { modele.exclusionsNonTransmises.remove(eleveId) }, modifier = Modifier.heightIn(min = 48.dp)) { Text(ExclusionRepli.PREVENUE) }
    }
    val a = appel
    if (a == null) {
        Titre("Séances du jour")
        MessageErreur(erreur)
        // Préparation : les listes du jour sont gardées (chiffrées, jusqu'à minuit) pour le gymnase ou la sortie.
        LaunchedEffect(Unit) { modele.preparerAppels() }
        Chargeur(aujourdHui(), modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.mesCreneaux(aujourdHui()), Chemins.listeCreneaux) }) { cr, _ ->
            if (cr.isEmpty()) Text("Aucune séance aujourd'hui.")
            LazyColumn {
                items(cr.sortedBy { it.heureDebut }, key = { it.id }) { s ->
                    Ligne(
                        "${s.heureDebut.take(5)}–${s.heureFin.take(5)} · ${s.classe}",
                        s.matiereLibelle + (s.salle?.let { " · salle $it" } ?: ""),
                        "Faire l'appel",
                        Modifier.clickable(role = Role.Button) {
                            lancer {
                                val j = aujourdHui()
                                val local = AppelHorsLigne.idLocal(s.id, j)
                                try {
                                    val ouvert = modele.cles.executer("ouvrir:${s.id}:$j") { k -> client.ouvrirAppel(s.id, j, k) }
                                    modele.journalAppel.renommer(local, ouvert.id)
                                    modele.enregistrerJournalAppel()
                                    appel = avecGestes(ouvert)
                                    if (ouvert.id in modele.journalAppel.appelsEnAttente()) envoyerLot(ouvert.id, valider = false)
                                } catch (e: ErreurApi.HorsLigne) {
                                    val liste = modele.lecteur!!.lire(AppelHorsLigne.CHEMIN_PREPARATION, AppelHorsLigne.listePreparee).valeur
                                    val prepare = liste.firstOrNull { it.creneauId == s.id && it.jour == j } ?: throw e
                                    appel = AppelHorsLigne.appelLocal(prepare, modele.journalAppel)
                                    bilan = "Sans réseau : la feuille préparée ce matin. Vos gestes restent sur le téléphone."
                                }
                            }
                        },
                    )
                    HorizontalDivider()
                }
            }
        }
        return
    }

    Titre("${a.classe} · ${a.matiereLibelle ?: ""}")
    val absents = a.lignes.count { it.etat == "absent" }
    val retards = a.lignes.count { it.etat == "retard" }
    Text("${a.lignes.size} élèves · $absents absent(s) · $retards retard(s)" + if (a.estClos) " · appel clos" else "")
    MessageErreur(erreur)
    val local = AppelHorsLigne.estLocal(a.id)
    val gestesAppel = modele.journalAppel.enAttente(a.id).size
    if (modele.journalAppel.validationDemandee(a.id)) Text(AppelHorsLigne.MESSAGE_VALIDATION_DIFFEREE, color = MaterialTheme.colorScheme.error)
    if (gestesAppel > 0 || modele.journalAppel.validationDemandee(a.id)) {
        Text(AppelHorsLigne.libelleEnAttente(gestesAppel), color = MaterialTheme.colorScheme.error)
        OutlinedButton(onClick = { lancer { envoyerLot(a.id, valider = false) } }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Envoyer maintenant") }
    }
    bilan?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    // Boutons au-dessus de la liste : une LazyColumn occupe toute la hauteur restante.
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(vertical = 8.dp)) {
        OutlinedButton(onClick = { appel = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") }
        if (!a.estClos) Button(onClick = { confirmer = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Valider l'appel") }
        if (a.estClos) BoutonIncoherencesAppel(modele, a.id, a.lignes.associate { it.eleveId to (it.eleveLabel ?: "Élève") })
    }
    if (!a.estClos && !local) {
        DicteeAppel(modele, a.id) { m ->
            val retard = m.etat == "retard"
            lancer {
                val code = m.etat
                modele.cles.executer("marquer:${a.id}:${m.eleveId}:$code:${m.minutes}", famille = "marquer:${a.id}:${m.eleveId}:") { k ->
                    if (retard) client.pointerRetard(a.id, m.eleveId, m.minutes!!, k) else client.marquer(a.id, m.eleveId, EtatAppel.ABSENT, k)
                }
                majLigne(m.eleveId, code)
            }
        }
    }
    a.consignes.forEach { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error) }
    BoutonUrgenceClasse(modele)
    LazyColumn(Modifier.fillMaxWidth()) {
        items(a.lignes, key = { it.eleveId }) { l ->
            Column(Modifier.padding(vertical = 6.dp)) {
                Text(l.eleveLabel ?: "Élève", style = MaterialTheme.typography.bodyLarge)
                l.libelleCourt?.let { Text(it.replaceFirstChar(Char::uppercase), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.tertiary) }
                BoutonAmenagements(modele, l.eleveId, l.eleveLabel ?: "l'élève")
                if (observe) BoutonObservation(modele, l.eleveId, l.eleveLabel ?: "l'élève")
                if (signale) BoutonPreoccupation(modele, l.eleveId, l.eleveLabel ?: "l'élève")
                if ((punit || incident) && !local) BoutonSanctions(modele, a.id, l.eleveId, l.eleveLabel ?: "l'élève", punit, incident)
                if (a.estClos) BoutonHistoriqueAppel(modele, a.id, l.eleveId, l.eleveLabel ?: "l'élève")
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                    EtatAppel.entries.forEachIndexed { i, e ->
                        SegmentedButton(
                            selected = l.etat == e.code,
                            onClick = {
                                if (a.estClos) {
                                    if (l.etat != e.code) corrige = l.eleveId to e
                                } else if (e == EtatAppel.RETARD) {
                                    retardDe = l.eleveId
                                } else if (local || modele.journalAppel.enAttente(a.id).isNotEmpty()) {
                                    // Des gestes attendent déjà : on garde l'ordre de saisie, tout part ensemble.
                                    noterLocalement(a.id, l.eleveId, e)
                                    lancer { envoyerLot(a.id, valider = false) }
                                } else {
                                    lancer {
                                        try {
                                            modele.cles.executer("marquer:${a.id}:${l.eleveId}:${e.code}", famille = "marquer:${a.id}:${l.eleveId}:") { k -> client.marquer(a.id, l.eleveId, e, k) }
                                            // Repartir de la valeur courante (deux marquages rapprochés).
                                            appel = appel?.let { cur -> cur.copy(lignes = cur.lignes.map { if (it.eleveId == l.eleveId) it.copy(etat = e.code) else it }) }
                                        } catch (x: ErreurApi.HorsLigne) {
                                            noterLocalement(a.id, l.eleveId, e)
                                            bilan = AppelHorsLigne.MESSAGE_COUPURE
                                        }
                                    }
                                }
                            },
                            shape = SegmentedButtonDefaults.itemShape(i, EtatAppel.entries.size),
                            modifier = Modifier.heightIn(min = 48.dp).semantics {
                                contentDescription = "${l.eleveLabel ?: "Élève"} : ${e.libelle}"
                                stateDescription = if (l.etat == e.code) "sélectionné" else "non sélectionné"
                            },
                        ) { Text(e.libelle) }
                    }
                }
            }
            HorizontalDivider()
        }
    }
    retardDe?.let { eleveId ->
        DialogueRetard(
            nom = a.lignes.firstOrNull { it.eleveId == eleveId }?.eleveLabel ?: "l'élève",
            annuler = { retardDe = null },
        ) { minutes ->
            retardDe = null
            if (local || modele.journalAppel.enAttente(a.id).isNotEmpty()) {
                noterLocalement(a.id, eleveId, EtatAppel.RETARD, minutes)
                lancer { envoyerLot(a.id, valider = false) }
            } else {
                lancer {
                    try {
                        modele.cles.executer("marquer:${a.id}:$eleveId:retard:$minutes", famille = "marquer:${a.id}:$eleveId:") { k -> client.pointerRetard(a.id, eleveId, minutes, k) }
                        majLigne(eleveId, EtatAppel.RETARD.code)
                    } catch (x: ErreurApi.HorsLigne) {
                        noterLocalement(a.id, eleveId, EtatAppel.RETARD, minutes)
                        bilan = AppelHorsLigne.MESSAGE_COUPURE
                    }
                }
            }
        }
    }
    corrige?.let { (eleveId, etat) ->
        DialogueCorrection(
            nom = a.lignes.firstOrNull { it.eleveId == eleveId }?.eleveLabel ?: "l'élève",
            etat = etat,
            annuler = { corrige = null },
        ) { minutes, motif, texte ->
            corrige = null
            lancer {
                val ligne = client.appelDetail(a.id).lignes.firstOrNull { it.eleveId == eleveId }
                    ?: throw IllegalStateException("Cet élève n'est plus sur la feuille.")
                val affiche = a.lignes.firstOrNull { it.eleveId == eleveId }?.etat
                if (ligne.etat != affiche) {
                    // Corrigée par quelqu'un d'autre depuis l'affichage : on montre, sans écraser.
                    majLigne(eleveId, ligne.etat)
                    bilan = CorrectionAppel.LIGNE_CHANGEE
                    return@lancer
                }
                val corps = CorrectionLigneBody(eleveId, etat.code, minutes, motif, texte, ligne.version)
                majLigne(eleveId, client.corrigerLigne(a.id, corps).etat)
                bilan = "Correction enregistrée."
            }
        }
    }
    if (confirmer) {
        // Action sensible : confirmation explicite (CLAUDE.md, sécurité).
        AlertDialog(properties = DIALOGUE_SECURISE, 
            onDismissRequest = { confirmer = false },
            title = { Text("Valider l'appel ?") },
            text = {
                val avance = a.coursAVenir?.let { "\n\nCe cours n'a pas commencé ($it) : les familles des absents seraient prévenues avant même le début." }.orEmpty()
                Text("$absents absent(s), $retards retard(s). Les familles seront prévenues. Vous pourrez encore corriger une ligne aujourd'hui, avec un motif.$avance")
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmer = false
                    lancer {
                        // Des gestes attendent : l'appel est validé dans le même lot, après eux (AS10).
                        if (local || modele.journalAppel.enAttente(a.id).isNotEmpty()) envoyerLot(a.id, valider = true)
                        else try {
                            appel = modele.cles.executer("clore:${a.id}") { k -> client.clore(a.id, k) }
                        } catch (e: ErreurApi.HorsLigne) {
                            modele.journalAppel.demanderValidation(a.id)
                            modele.enregistrerJournalAppel()
                            enAttente = modele.journalAppel.nbEnAttente()
                            bilan = AppelHorsLigne.MESSAGE_VALIDATION_DIFFEREE
                        }
                    }
                }) { Text(if (a.coursAVenir == null) "Valider" else "Valider quand même") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

@Composable
private fun DialogueRetard(nom: String, annuler: () -> Unit, valider: (Int) -> Unit) {
    var saisie by rememberSaveable { mutableStateOf("") }
    val minutes = CorrectionAppel.minutes(saisie)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = annuler,
        title = { Text("Retard de $nom") },
        text = { OutlinedTextField(value = saisie, onValueChange = { saisie = it }, label = { Text("Minutes de retard") }, singleLine = true) },
        confirmButton = { TextButton(enabled = minutes != null, onClick = { minutes?.let(valider) }) { Text("Noter le retard") } },
        dismissButton = { TextButton(onClick = annuler) { Text("Annuler") } },
    )
}

@Composable
private fun DialogueCorrection(nom: String, etat: EtatAppel, annuler: () -> Unit, valider: (Int?, String, String?) -> Unit) {
    var saisie by rememberSaveable { mutableStateOf("") }
    var motif by rememberSaveable { mutableStateOf(CorrectionAppel.MOTIFS.first().first) }
    var texte by rememberSaveable { mutableStateOf("") }
    val retard = etat == EtatAppel.RETARD
    val minutes = if (retard) CorrectionAppel.minutes(saisie) else null
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = annuler,
        title = { Text("Corriger : $nom, ${etat.libelle.lowercase()}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (retard) OutlinedTextField(value = saisie, onValueChange = { saisie = it }, label = { Text("Minutes de retard") }, singleLine = true)
                CorrectionAppel.MOTIFS.forEach { (code, libelle) ->
                    FilterChip(selected = motif == code, onClick = { motif = code }, label = { Text(libelle) })
                }
                OutlinedTextField(value = texte, onValueChange = { texte = it.take(200) }, label = { Text("Précision (facultatif)") })
            }
        },
        confirmButton = {
            TextButton(enabled = !retard || minutes != null, onClick = { valider(minutes, motif, texte.trim().ifEmpty { null }) }) { Text("Corriger") }
        },
        dismissButton = { TextButton(onClick = annuler) { Text("Annuler") } },
    )
}

// ---------- Famille : enfants, absences ----------

/** [rubrique] : rubrique de l'espace famille que l'écran montre ; fermée pour l'enfant choisi, l'écran le dit au lieu d'appeler le serveur. */
@Composable
internal fun AvecEnfants(modele: AppModele, rubrique: String? = null, contenu: @Composable (EnfantFamille) -> Unit) {
    var choisi by rememberSaveable { mutableStateOf<String?>(null) }
    Chargeur("enfants", modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.ENFANTS, Chemins.listeEnfants) }) { enfants, _ ->
        if (enfants.isEmpty()) {
            Text("Aucun enfant rattaché à votre compte dans cet établissement.")
        } else {
            val e = enfants.firstOrNull { it.id == choisi } ?: enfants.first()
            ChoixEnfant(enfants, e) { choisi = it.id }
            if (rubrique == null || e.ouvre(rubrique)) contenu(e)
            else Text("Cette rubrique n'est pas ouverte sur votre compte pour ${e.prenom}. L'établissement peut vous renseigner.")
        }
    }
}

@Composable
private fun EcranAbsences(modele: AppModele) {
    val client = modele.client!!
    var aJustifier by remember { mutableStateOf<Absence?>(null) }
    var motif by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState())) { AvecEnfants(modele) { enfant ->
        Chargeur(enfant.id, modele::sessionPerdue, { direct(client.resumeEnfant(enfant.id)) }) { r, recharger ->
            if (enfant.peutJustifierAbsence) ActionsAbsencesFamille(modele, enfant, recharger)
            Titre("Absences à justifier")
            if (r.absencesAJustifier.isEmpty()) Text("Aucune absence à justifier pour ${enfant.prenom}.")
            r.absencesAJustifier.forEach { a ->
                Ligne(
                    if (a.debut == a.fin) "Le ${dateFr(a.debut)}" else "Du ${dateFr(a.debut)} au ${dateFr(a.fin)}",
                    a.motif,
                    if (enfant.peutJustifierAbsence) "Justifier" else null,
                    if (enfant.peutJustifierAbsence) Modifier.clickable(role = Role.Button) { aJustifier = a; motif = "" } else Modifier,
                )
                HorizontalDivider()
            }
            if (!enfant.peutJustifierAbsence) Text("Votre compte n'a pas le droit de justifier les absences de cet enfant.")
            if (r.carnetASigner.isNotEmpty()) {
                Titre("Carnet à signer")
                r.carnetASigner.forEach {
                    Ligne(it.titre, dateFr(it.dateEntree))
                    if (it.corps.isNotBlank()) Text(it.corps, style = MaterialTheme.typography.bodyMedium)
                    SignerCarnet(modele, it.id, it.titre, recharger)
                }
            }
            MessageErreur(erreur)
            val a = aJustifier
            if (a != null) {
                AlertDialog(properties = DIALOGUE_SECURISE, 
                    onDismissRequest = { aJustifier = null },
                    title = { Text("Justifier l'absence du ${dateFr(a.debut)}") },
                    text = {
                        OutlinedTextField(motif, { motif = it.take(500) }, label = { Text("Motif") }, minLines = 2)
                    },
                    confirmButton = {
                        TextButton(enabled = motif.isNotBlank() && !envoi, onClick = {
                            envoi = true
                            portee.launch {
                                erreur = null
                                try {
                                    modele.cles.executer("justifier:${a.id}:$motif", famille = "justifier:${a.id}:") { k -> client.justifierAbsence(a.id, motif, k) }
                                    aJustifier = null
                                    recharger()
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    erreur = e.message
                                    aJustifier = null
                                } finally {
                                    envoi = false
                                }
                            }
                        }) { Text("Envoyer") }
                    },
                    dismissButton = { TextButton(onClick = { aJustifier = null }) { Text("Annuler") } },
                )
            }
        }
    } }
}

// ---------- Notes (élève, famille) ----------

@Composable
private fun ListeNotes(modele: AppModele, eleveId: String) {
    Chargeur(eleveId, modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.notes(eleveId), Chemins.listeNotes) }) { notes, _ ->
        if (notes.isEmpty()) Text("Aucune note pour le moment.")
        LazyColumn {
            items(notes.sortedByDescending { it.dateNote }, key = { it.id }) { n ->
                Ligne(n.matiereLibelle ?: "Matière", listOfNotNull(n.libelle, dateFr(n.dateNote)).joinToString(" · "), "${note(n.valeur)}/${note(n.sur)}")
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun EcranNotes(modele: AppModele, c: EtatConnexion.Connecte) {
    when (c.espace.profil) {
        Profil.ELEVE -> c.me.eleveId?.let { ListeNotes(modele, it) } ?: Text("Compte élève non lié.")
        Profil.FAMILLE -> AvecEnfants(modele) { e ->
            if (e.peutVoirNotes) ListeNotes(modele, e.id) else Text("Votre compte n'a pas accès aux notes de cet enfant.")
        }
        else -> Text("Consultez les notes d'un élève depuis le web.")
    }
}

// ---------- Cahier de textes ----------

@Composable
private fun ListeCahier(modele: AppModele, chemin: String, classe: String? = null) {
    Chargeur(chemin, modele::sessionPerdue, { modele.lecteur!!.lire(chemin, Chemins.listeCahier) }) { liste, _ ->
        val saisies = liste.filter { (classe == null || it.classe == classe) && it.contenu != null }
            .sortedByDescending { it.jour + it.heureDebut }
        if (saisies.isEmpty()) Text("Aucune séance renseignée ces deux dernières semaines.")
        // Colonne simple : l'écran parent défile déjà (travaux à faire au-dessus).
        saisies.forEach { s ->
            val c = s.contenu ?: return@forEach
            Ligne("${s.matiereLibelle} · ${dateFr(s.jour)}", listOf(c.contenu, c.ressources).filter { it.isNotBlank() }.joinToString("\n"))
            HorizontalDivider()
        }
    }
}

@Composable
private fun EcranAgenda(modele: AppModele, c: EtatConnexion.Connecte) {
    when (c.espace.profil) {
        // Travaux à faire (socle 20) : l'élève les coche, la famille les lit ; puis le cahier de textes de la classe.
        Profil.ELEVE -> Column(Modifier.verticalScroll(rememberScrollState())) {
            TravauxAFaire(modele, null, peutCocher = true)
            Titre("Cahier de textes")
            ListeCahier(modele, Chemins.cahierEleve(c.me.eleveId, aujourdHui()))
        }
        Profil.FAMILLE -> Column(Modifier.verticalScroll(rememberScrollState())) { AvecEnfants(modele, "cahier") {
            TravauxAFaire(modele, it.id, peutCocher = false)
            Titre("Cahier de textes")
            ListeCahier(modele, Chemins.cahierEleve(it.id, aujourdHui()))
        } }
        else -> AgendaPersonnel(modele)
    }
}

/** Personnel : cahier de textes d'une des classes de ses séances du jour (le serveur borne au périmètre). */
@Composable
private fun AgendaPersonnel(modele: AppModele) {
    var choisie by rememberSaveable { mutableStateOf<String?>(null) }
    Chargeur("agenda-classes", modele::sessionPerdue, { modele.lecteur!!.lire(Chemins.mesCreneaux(aujourdHui()), Chemins.listeCreneaux) }) { cr, _ ->
        val classes = cr.map { it.classe }.distinct().sorted()
        if (classes.isEmpty()) {
            Text("Aucune classe dans vos séances du jour. Le cahier de textes complet est sur le web.")
        } else {
            val classe = choisie?.takeIf { it in classes } ?: classes.first()
            if (classes.size > 1) {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(bottom = 8.dp)) {
                    items(classes, key = { it }) { k ->
                        FilterChip(selected = k == classe, onClick = { choisie = k }, label = { Text(k) }, modifier = Modifier.heightIn(min = 48.dp))
                    }
                }
            }
            Column(Modifier.verticalScroll(rememberScrollState())) { ListeCahier(modele, Chemins.cahierSeances(aujourdHui()), classe) }
        }
    }
}

// ---------- Emploi du temps ----------

@Composable
private fun EcranEdt(modele: AppModele, c: EtatConnexion.Connecte) {
    when (c.espace.profil) {
        Profil.ELEVE -> c.me.eleveId?.let { MaSemaine(modele, c.me.userId, it) }
        Profil.FAMILLE -> AvecEnfants(modele, "emploi_du_temps") { e -> MaSemaine(modele, c.me.userId, e.id) }
        else -> MaSemaine(modele, c.me.userId, null)
    }
}
