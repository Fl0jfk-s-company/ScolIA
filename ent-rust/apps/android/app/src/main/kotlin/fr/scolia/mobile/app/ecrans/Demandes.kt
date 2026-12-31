package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DecisionHseBody
import fr.scolia.mobile.core.Demandes
import fr.scolia.mobile.core.DemandesAValider
import fr.scolia.mobile.core.DemandeFile
import fr.scolia.mobile.core.DemandeGuichet
import fr.scolia.mobile.core.EnveloppeHse
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneCopies
import fr.scolia.mobile.core.LigneHse
import fr.scolia.mobile.core.NatureGuichet
import fr.scolia.mobile.core.PeriodesStage
import fr.scolia.mobile.core.annulerDemande
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.RadioButton
import androidx.compose.ui.semantics.Role
import fr.scolia.mobile.core.copiesAValider
import fr.scolia.mobile.core.deposerDemande
import fr.scolia.mobile.core.dossierDemande
import fr.scolia.mobile.core.ecrireDansDemande
import fr.scolia.mobile.core.deciderHse
import fr.scolia.mobile.core.enveloppeHse
import fr.scolia.mobile.core.guichetDemandes
import fr.scolia.mobile.core.hseADecider
import fr.scolia.mobile.core.maFileDemandes
import fr.scolia.mobile.core.mesDemandes
import fr.scolia.mobile.core.periodesStage
import fr.scolia.mobile.core.prendreDemandeFile
import fr.scolia.mobile.core.VERSION_INTROUVABLE
import fr.scolia.mobile.core.validerCopies
import fr.scolia.mobile.core.versionsFileDemandes
import kotlinx.coroutines.launch

/** Déclarations des écrans des modules « Demandes », « Demandes à valider » et « Stages » (une ligne chacune dans [RegistreEcrans]). */
val ecranDemandes = EcranDeclare(Demandes.MODULE) { m, _, _ -> EcranDemandes(m) }
val ecranDemandesAValider = EcranDeclare(DemandesAValider.MODULE) { m, _, _ -> EcranDemandesAValider(m) }
val ecranStages = EcranDeclare(PeriodesStage.MODULE) { m, _, _ -> EcranStages(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Un geste en attente de confirmation. `motifObligatoire` : le motif doit être rempli ; `motifAffiche` : le champ est montré. */
private class GesteDemande(val code: String, val libelle: String, val question: String, val motifObligatoire: Boolean = false, val motifAffiche: Boolean = false)

/**
 * Exécute un geste d'écriture sous confirmation, avec les mêmes issues partout : session perdue, appli trop ancienne, coupure
 * (message dédié), refus du serveur (message tel quel). Dans tous les cas la liste est relue.
 */
private suspend fun <T> ecrire(modele: AppModele, intention: String, onErreur: (String?) -> Unit, bloc: suspend (String) -> T): T? =
    try {
        modele.cles.executer(intention) { k -> bloc(k) }
    } catch (x: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue(); null
    } catch (x: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(x.message); null
    } catch (x: kotlinx.coroutines.CancellationException) {
        throw x
    } catch (x: ErreurApi.HorsLigne) {
        onErreur(Demandes.MESSAGE_COUPURE); null
    } catch (x: Exception) {
        onErreur(x.message); null
    }

private enum class VueDemandes { MES, DEPOSER, FILE, COPIES }

/**
 * Demandes à l'établissement (socle N1) : ouvrir une demande et y répondre, déposer une demande au guichet, suivre ses demandes et les annuler ; pour un
 * traitant, « Ma file » et la prise en charge. Le serveur juge tout. Aucune copie hors ligne ; aucun nom de demandeur dans la file.
 */
@Composable
fun EcranDemandes(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var vue by remember { mutableStateOf(VueDemandes.MES) }
    var version by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var annulation by remember { mutableStateOf<DemandeGuichet?>(null) }
    var prise by remember { mutableStateOf<DemandeFile?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var ouverte by remember { mutableStateOf<String?>(null) }
    ouverte?.let { id ->
        Dossier(modele, id) { ouverte = null; version++ }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demandes")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("demandes-info")) { Text(it, Modifier.padding(16.dp)) } }
        MessageErreur(erreur)
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ vue = VueDemandes.MES; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("demandes-onglet-mes")) { Text("Mes demandes") }
            Button({ vue = VueDemandes.DEPOSER; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("demandes-onglet-deposer")) { Text("Déposer") }
            OutlinedButton({ vue = VueDemandes.FILE; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("demandes-onglet-file")) { Text("Ma file") }
            OutlinedButton({ vue = VueDemandes.COPIES; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("demandes-onglet-copies")) { Text("Copies") }
        }
        when (vue) {
            VueDemandes.MES -> Chargeur("demandes-mes#$version", modele::sessionPerdue, { directe(Demandes.ordonner(client.mesDemandes())) }) { l, recharger ->
                if (l.isEmpty()) Text("Aucune demande.", style = MaterialTheme.typography.bodyMedium)
                l.forEach { d ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).clickable(role = Role.Button) { ouverte = d.id }.testTag("demande-ouvrir-${d.id}")) { Ligne(Demandes.titre(d), Demandes.detail(d)) }
                        if (Demandes.annulable(d)) {
                            OutlinedButton({ erreur = null; annulation = d }, Modifier.heightIn(min = 48.dp).testTag("demande-annuler-${d.id}")) { Text("Annuler") }
                        }
                    }
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
            VueDemandes.COPIES -> VueCopies(modele)
            VueDemandes.DEPOSER -> Deposer(modele, onDepose = { info = "Demande ${it} déposée."; version++; vue = VueDemandes.MES })
            VueDemandes.FILE -> Chargeur("demandes-file#$version", modele::sessionPerdue, { directe(Demandes.ordonnerFile(client.maFileDemandes())) }) { l, recharger ->
                if (l.isEmpty()) Text("Aucune demande dans votre file.", style = MaterialTheme.typography.bodyMedium)
                l.forEach { d ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f).clickable(role = Role.Button) { ouverte = d.id }.testTag("demande-ouvrir-${d.id}")) { Ligne(Demandes.titreFile(d), Demandes.detailFile(d)) }
                        if (Demandes.prenable(d)) {
                            OutlinedButton({ erreur = null; prise = d }, Modifier.heightIn(min = 48.dp).testTag("demande-prendre-${d.id}")) { Text("Prendre") }
                        }
                    }
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
        }
    }
    annulation?.let { d ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) annulation = null },
            title = { Text(Demandes.questionAnnuler(d)) },
            text = { Text("La demande est retirée ; vous pourrez en déposer une nouvelle.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("demande-annuler-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        val r = ecrire(modele, Demandes.intention("annuler", d.id), { erreur = it }) { k -> client.annulerDemande(d.id, d.version, k) }
                        if (r != null) info = "Demande ${d.numero} annulée."
                        version++
                        envoi = false
                        annulation = null
                    }
                }) { Text("Annuler la demande") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { annulation = null }) { Text("Retour") } },
        )
    }
    prise?.let { d ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) prise = null },
            title = { Text(Demandes.questionPrendre(d)) },
            text = { Text("La demande vous est attribuée ; le traitement se poursuit sur le web.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("demande-prendre-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        val r = ecrire(modele, Demandes.intention("prendre", d.id), { erreur = it }) { k -> client.prendreDemandeFile(d.id, d.version, k) }
                        if (r != null) info = "Demande ${d.numero} prise en charge."
                        version++
                        envoi = false
                        prise = null
                    }
                }) { Text("Prendre en charge") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { prise = null }) { Text("Retour") } },
        )
    }
}

@Composable
private fun Deposer(modele: AppModele, onDepose: (String) -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var choisie by remember { mutableStateOf<NatureGuichet?>(null) }
    var objet by remember { mutableStateOf("") }
    var texte by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var saisies by remember { mutableStateOf<Map<String, String>>(emptyMap()) }
    val corps = Demandes.corps(choisie, objet, texte, saisies)
    Chargeur("demandes-guichet", modele::sessionPerdue, { directe(client.guichetDemandes()) }) { g, _ ->
        Text(Demandes.AVERTISSEMENT_URGENCE, style = MaterialTheme.typography.bodySmall)
        Text("Que souhaitez-vous demander ?", style = MaterialTheme.typography.titleMedium)
        Demandes.nomsDeposables(g).forEach { n ->
            Column(Modifier.fillMaxWidth().clickable(role = Role.Button) { choisie = n; erreur = null; saisies = emptyMap() }.testTag("nature-${n.code}")) {
                Ligne((if (choisie?.code == n.code) "● " else "○ ") + n.libelle, Demandes.descriptionNature(n))
            }
        }
        val web = Demandes.surLeWeb(g)
        if (web.isNotEmpty()) Text("Sur le web : " + web.joinToString(", ") { it.libelle } + ".", style = MaterialTheme.typography.bodySmall)
        choisie?.champs?.forEach { c ->
            val v = saisies[c.code].orEmpty()
            fun poser(x: String) { saisies = saisies + (c.code to x) }
            val libelle = Demandes.libelleChamp(c.code) + if (c.obligatoire) " *" else ""
            when (c.genre) {
                "liste" -> {
                    Text(libelle, style = MaterialTheme.typography.labelMedium)
                    c.options.forEach { o ->
                        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(v == o, onClick = { poser(o) }, role = Role.RadioButton).testTag("champ-${c.code}-$o"), verticalAlignment = Alignment.CenterVertically) {
                            RadioButton(v == o, onClick = null)
                            Text(Demandes.enMots(o), Modifier.padding(start = 8.dp))
                        }
                    }
                }
                "oui_non" -> Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(libelle, Modifier.weight(1f))
                    Switch(v == "oui", { poser(if (it) "oui" else "") }, Modifier.testTag("champ-${c.code}"))
                }
                else -> OutlinedTextField(v, { poser(it.take(1000)) }, label = { Text(libelle) }, modifier = Modifier.fillMaxWidth().testTag("champ-${c.code}"))
            }
        }
        OutlinedTextField(objet, { objet = it.take(Demandes.MAX_OBJET) }, label = { Text("Objet") }, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(texte, { texte = it.take(Demandes.MAX_TEXTE) }, label = { Text("Précisions (facultatif)") }, minLines = 3, modifier = Modifier.fillMaxWidth())
        MessageErreur(erreur)
        Button(onClick = { erreur = null; confirmer = true }, enabled = corps != null && !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("demande-deposer")) { Text("Déposer la demande") }
    }
    if (confirmer && corps != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Déposer cette demande ?") },
            text = { Text("${choisie?.libelle} · ${corps.objet}") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("demande-deposer-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        val r = ecrire(modele, Demandes.intentionDepot(corps), { erreur = it }) { k -> client.deposerDemande(corps, k) }
                        envoi = false
                        confirmer = false
                        if (r != null) onDepose(r.numero)
                    }
                }) { Text("Déposer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/** La page d'une demande : le texte, les échanges et la réponse. Les fichiers joints se lisent sur le web. */
@Composable
private fun Dossier(modele: AppModele, id: String, onRetour: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var reponse by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = onRetour, modifier = Modifier.heightIn(min = 48.dp).testTag("demande-retour")) { Text("Retour") }
        Chargeur("demande-$id#$version", modele::sessionPerdue, { directe(client.dossierDemande(id)) }) { d, _ ->
            Titre(d.objet ?: d.nature)
            Text("${d.numero} · ${d.nature} · ${Demandes.libelleStatut(d.statut)}", style = MaterialTheme.typography.bodySmall)
            d.demandeur?.let { Text("Demandée par $it") }
            d.texte?.let { Text(it) }
            HorizontalDivider()
            if (d.messages.isEmpty()) Text("Aucun message pour le moment.", style = MaterialTheme.typography.bodyMedium)
            d.messages.forEach { x ->
                Ligne(x.texte ?: "Message retiré.", x.auteur + " · " + Demandes.date(x.le) + if (x.interne) " · note interne" else "")
                HorizontalDivider()
            }
            MessageErreur(erreur)
            if (d.peutRepondre) {
                OutlinedTextField(reponse, { reponse = it.take(Demandes.MAX_TEXTE) }, label = { Text(if (d.coteService) "Réponse au demandeur" else "Votre message") }, minLines = 3, modifier = Modifier.fillMaxWidth().testTag("demande-reponse"))
                Button(
                    enabled = reponse.isNotBlank() && !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("demande-repondre"),
                    onClick = {
                        envoi = true
                        erreur = null
                        portee.launch {
                            val r = ecrire(modele, "demande-repondre:$id:$reponse", { erreur = it }) { k -> client.ecrireDansDemande(id, reponse, k) }
                            envoi = false
                            if (r != null) { reponse = ""; version++ }
                        }
                    },
                ) { Text("Envoyer") }
            }
        }
    }
}

private enum class VueValidation { HSE, COPIES }

/** Décisions : HSE (accorder, accorder en partie, refuser) et tirages de copies (valider, refuser), pour qui en a le droit. */
@Composable
fun EcranDemandesAValider(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var vue by remember { mutableStateOf(VueValidation.HSE) }
    var version by remember { mutableIntStateOf(0) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var hse by remember { mutableStateOf<LigneHse?>(null) }
    var enveloppe by remember { mutableStateOf<EnveloppeHse?>(null) }
    var copies by remember { mutableStateOf<LigneCopies?>(null) }
    var geste by remember { mutableStateOf<GesteDemande?>(null) }
    var motif by remember { mutableStateOf<String?>(null) }
    var motifDepassement by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("") }
    var volume by remember { mutableStateOf("") }
    var versions by remember { mutableStateOf<Map<String, Int>>(emptyMap()) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demandes à valider")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("valider-info")) { Text(it, Modifier.padding(16.dp)) } }
        MessageErreur(erreur)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ vue = VueValidation.HSE; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("valider-onglet-hse")) { Text("HSE") }
            OutlinedButton({ vue = VueValidation.COPIES; info = null; erreur = null }, Modifier.heightIn(min = 48.dp).testTag("valider-onglet-copies")) { Text("Copies") }
        }
        when (vue) {
            VueValidation.HSE -> Chargeur("valider-hse#$version", modele::sessionPerdue, {
                enveloppe = try { client.enveloppeHse() } catch (x: ErreurApi.Interdit) { null }
                versions = try { client.versionsFileDemandes() } catch (x: ErreurApi.Interdit) { emptyMap() }
                directe(client.hseADecider())
            }) { l, recharger ->
                enveloppe?.let { Text(DemandesAValider.resumeEnveloppe(it), style = MaterialTheme.typography.bodyMedium) }
                if (l.isEmpty()) Text("Aucune demande d'HSE à décider.", style = MaterialTheme.typography.bodyMedium)
                l.forEach { x ->
                    Column(Modifier.fillMaxWidth().clickable(role = Role.Button) { erreur = null; info = null; motif = null; motifDepassement = ""; volume = ""; hse = x }.testTag("hse-${x.demandeId}")) {
                        Ligne(DemandesAValider.titreHse(x), DemandesAValider.detailHse(x))
                    }
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
            VueValidation.COPIES -> Chargeur("valider-copies#$version", modele::sessionPerdue, { directe(client.copiesAValider()) }) { l, recharger ->
                if (l.isEmpty()) Text("Aucun tirage à valider.", style = MaterialTheme.typography.bodyMedium)
                l.forEach { x ->
                    Column(Modifier.fillMaxWidth().clickable(role = Role.Button) { erreur = null; info = null; note = ""; copies = x }.testTag("copies-${x.demandeId}")) {
                        Ligne(DemandesAValider.titreCopies(x), DemandesAValider.detailCopies(x))
                    }
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
        }
    }
    // Choix du geste sur une HSE : trois boutons, puis confirmation avec motif.
    hse?.let { x ->
        if (geste == null) {
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { hse = null },
                title = { Text(DemandesAValider.titreHse(x)) },
                text = { Text(DemandesAValider.detailHse(x) + if (DemandesAValider.depasse(x, enveloppe)) "\nDépasse ce qui reste de l'enveloppe : un motif est obligatoire." else "") },
                confirmButton = {
                    Column {
                        val dep = DemandesAValider.depasse(x, enveloppe)
                        TextButton({ motif = null; motifDepassement = ""; volume = ""; geste = GesteDemande("accordee", "Accorder", DemandesAValider.questionHse(x, "Accorder"), dep, dep) }, Modifier.testTag("hse-accorder")) { Text("Accorder") }
                        TextButton({ motif = null; motifDepassement = ""; volume = ""; geste = GesteDemande("accordee_partiellement", "Accorder en partie", DemandesAValider.questionHse(x, "Accorder en partie"), true, true) }, Modifier.testTag("hse-partiel")) { Text("Accorder en partie") }
                        TextButton({ motif = null; motifDepassement = ""; volume = ""; geste = GesteDemande("refusee", "Refuser", DemandesAValider.questionHse(x, "Refuser"), true, true) }, Modifier.testTag("hse-refuser")) { Text("Refuser") }
                    }
                },
                dismissButton = { TextButton(onClick = { hse = null }) { Text("Retour") } },
            )
        } else {
            val g = geste!!
            val quartsAccordes = if (g.code == "accordee_partiellement") DemandesAValider.quartsDepuisHeures(volume) else null
            val dep = g.code != "refusee" && DemandesAValider.depasse(x, enveloppe, quartsAccordes)
            val decision = DemandesAValider.decision(g.code, 0, motif, volume, dep, x.volumeDemandeQuarts, motifDepassement)
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) { geste = null } },
                title = { Text(g.question) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (g.code == "accordee_partiellement") {
                            OutlinedTextField(volume, { volume = it.take(6) }, label = { Text("Volume accordé (heures, ex. 1,5)") }, modifier = Modifier.fillMaxWidth().testTag("hse-volume"))
                        }
                        if (g.code != "accordee") {
                            Text("Motif (obligatoire)", style = MaterialTheme.typography.labelMedium)
                            DemandesAValider.MOTIFS_DECISION.forEach { (code, libelle) ->
                                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(motif == code, onClick = { motif = code }, role = Role.RadioButton).testTag("hse-motif-$code"), verticalAlignment = Alignment.CenterVertically) {
                                    RadioButton(motif == code, onClick = null)
                                    Text(libelle, Modifier.padding(start = 8.dp))
                                }
                            }
                        }
                        if (dep) {
                            Text("Dépasse ce qui reste de l'enveloppe : confirmez en indiquant un motif.", style = MaterialTheme.typography.bodyMedium)
                            OutlinedTextField(motifDepassement, { motifDepassement = it.take(DemandesAValider.MAX_MOTIF) }, label = { Text("Motif du dépassement (obligatoire)") }, minLines = 2, modifier = Modifier.fillMaxWidth().testTag("hse-motif-depassement"))
                        }
                    }
                },
                confirmButton = {
                    TextButton(enabled = !envoi && decision != null, modifier = Modifier.testTag("hse-confirmer"), onClick = {
                        envoi = true
                        portee.launch {
                            val r = ecrire(modele, DemandesAValider.intention(g.code, x.demandeId, (motif ?: "") + motifDepassement + volume), { erreur = it }) { k ->
                                val v = versions[x.demandeId] ?: throw IllegalStateException(VERSION_INTROUVABLE)
                                client.deciderHse(x.demandeId, decision!!.copy(version = v), k)
                            }
                            if (r != null) info = "Demande ${x.numero} : décision enregistrée (${DemandesAValider.duree(r.volumeAccordeQuarts.toLong())} accordées)."
                            version++
                            envoi = false
                            geste = null
                            hse = null
                        }
                    }) { Text(g.libelle) }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
            )
        }
    }
    copies?.let { x ->
        var accepter by remember(x.demandeId) { mutableStateOf(true) }
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) copies = null },
            title = { Text(DemandesAValider.questionCopies(x, accepter)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(DemandesAValider.detailCopies(x))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Valider", Modifier.weight(1f))
                        Switch(accepter, { accepter = it }, Modifier.testTag("copies-accepter"))
                    }
                    OutlinedTextField(note, { note = it.take(DemandesAValider.MAX_MOTIF) }, label = { Text(if (accepter) "Note (facultatif)" else "Note (obligatoire pour un refus)") }, modifier = Modifier.fillMaxWidth().testTag("copies-note"))
                }
            },
            confirmButton = {
                TextButton(enabled = !envoi && DemandesAValider.noteCopies(note, accepter), modifier = Modifier.testTag("copies-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        val r = ecrire(modele, DemandesAValider.intention("copies-$accepter", x.demandeId, note), { erreur = it }) { k -> client.validerCopies(x.demandeId, accepter, note, k) }
                        if (r != null) info = "Tirage ${x.numero} : ${if (accepter) "validé" else "refusé"}."
                        version++
                        envoi = false
                        copies = null
                        note = ""
                    }
                }) { Text(if (accepter) "Valider" else "Refuser") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { copies = null }) { Text("Retour") } },
        )
    }
}

/** Périodes de stage de l'établissement, en lecture (socle 39, ST1). */
@Composable
fun EcranStages(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Stages")
        Chargeur("stages-periodes", modele::sessionPerdue, { directe(PeriodesStage.ordonner(client.periodesStage())) }) { l, recharger ->
            if (l.isEmpty()) Text(PeriodesStage.AUCUNE, style = MaterialTheme.typography.bodyMedium)
            l.forEach { p ->
                Ligne(PeriodesStage.titre(p), PeriodesStage.detail(p), modifier = Modifier.testTag("periode-${p.id}"))
                HorizontalDivider()
            }
            Text("La création des périodes et le carnet d'organismes se font sur le web.", style = MaterialTheme.typography.bodySmall)
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }
}
