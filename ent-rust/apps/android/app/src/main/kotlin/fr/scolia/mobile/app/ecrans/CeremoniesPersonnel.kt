package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CeremoniePersonnel
import fr.scolia.mobile.core.CeremoniesPersonnel
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.TransitionCeremonie
import fr.scolia.mobile.core.ceremoniesPersonnel
import fr.scolia.mobile.core.changerEtatCeremonie
import fr.scolia.mobile.core.creerCeremonie
import fr.scolia.mobile.core.listeCeremonie
import fr.scolia.mobile.core.reponsesCeremonie
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Cérémonies de remise des diplômes, côté personnel (socle 38, EX15) : créer, suivre les réponses (en nombres), lire la liste
 * des élèves qui peuvent y figurer, envoyer les convocations, marquer tenue ou annuler. L'envoi aux familles et l'annulation
 * demandent une confirmation. Rien n'est gardé hors ligne ; l'invitation des élèves, les accords et les oppositions : web.
 */
@Composable
fun EcranCeremoniesPersonnel(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var ouverte by remember { mutableStateOf<CeremoniePersonnel?>(null) }
    var creation by remember { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Cérémonies de remise")
        val c = ouverte
        when {
            c != null -> {
                OutlinedButton(onClick = { ouverte = null; version++ }, Modifier.heightIn(min = 48.dp).testTag("cer-retour")) { Text("Les cérémonies") }
                DetailCeremonie(modele, c) { ouverte = null; version++ }
            }
            creation -> {
                OutlinedButton(onClick = { creation = false }, Modifier.heightIn(min = 48.dp).testTag("cer-retour")) { Text("Les cérémonies") }
                CreationCeremonie(modele) { creation = false; version++ }
            }
            else -> {
                Button(onClick = { creation = true }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cer-creer")) { Text("Créer une cérémonie") }
                Text(CeremoniesPersonnel.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Chargeur("ceremonies-$version", modele::sessionPerdue, {
                    Lecture(CeremoniesPersonnel.ordonner(modele.client!!.ceremoniesPersonnel()), false, System.currentTimeMillis())
                }) { l, _ ->
                    if (l.isEmpty()) Text("Aucune cérémonie préparée.", Modifier.testTag("cer-aucune"))
                    l.forEach { x ->
                        Card(Modifier.fillMaxWidth().testTag("cer-${x.id}")) {
                            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(x.titre, style = MaterialTheme.typography.titleMedium)
                                Text(CeremoniesPersonnel.detail(x), color = MaterialTheme.colorScheme.onSurfaceVariant)
                                Button(onClick = { ouverte = x }, Modifier.heightIn(min = 48.dp).testTag("cer-ouvrir-${x.id}")) { Text("Ouvrir") }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CreationCeremonie(modele: AppModele, termine: () -> Unit) {
    var titre by remember { mutableStateOf("") }
    var lieu by remember { mutableStateOf("") }
    var date by remember { mutableStateOf("") }
    var heure by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val e = CeremoniesPersonnel.erreurCreation(titre, lieu, date, heure)
    Titre("Nouvelle cérémonie")
    MessageErreur(erreur)
    OutlinedTextField(titre, { titre = it }, label = { Text("Titre") }, modifier = Modifier.fillMaxWidth().testTag("cer-titre"))
    OutlinedTextField(lieu, { lieu = it }, label = { Text("Lieu (facultatif)") }, modifier = Modifier.fillMaxWidth().testTag("cer-lieu"))
    OutlinedTextField(date, { date = it }, label = { Text("Date (jj/mm/aaaa)") }, modifier = Modifier.fillMaxWidth().testTag("cer-date"))
    OutlinedTextField(heure, { heure = it }, label = { Text("Heure (hh:mm)") }, isError = tente && e != null, supportingText = { if (tente && e != null) Text(e) }, modifier = Modifier.fillMaxWidth().testTag("cer-heure"))
    Button(
        enabled = !envoi,
        onClick = {
            tente = true
            if (e == null) {
                val corps = CeremoniesPersonnel.corpsCreation(titre, lieu, date, heure)
                envoi = true
                portee.launch {
                    try {
                        erreur = null
                        modele.cles.executer(CeremoniesPersonnel.intentionCreation(corps)) { k -> modele.client!!.creerCeremonie(corps, k) }
                        termine()
                    } catch (x: CancellationException) { throw x } catch (x: Exception) {
                        when (x) {
                            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                            is ErreurApi.HorsLigne -> erreur = "Pas de réseau : la cérémonie n'est pas créée. Réessaie, elle ne sera pas créée deux fois."
                            else -> erreur = x.message
                        }
                    } finally { envoi = false }
                }
            }
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cer-enregistrer"),
    ) { Text("Créer") }
}

@Composable
private fun DetailCeremonie(modele: AppModele, c: CeremoniePersonnel, termine: () -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    var etat by remember { mutableStateOf(c.etat) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    var confirmer by remember { mutableStateOf<TransitionCeremonie?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun appliquer(t: TransitionCeremonie) {
        envoi = true
        portee.launch {
            try {
                erreur = null
                modele.cles.executer(CeremoniesPersonnel.intentionEtat(c.id, t.vers)) { k -> modele.client!!.changerEtatCeremonie(c.id, t.vers, k) }
                etat = t.vers
                resultat = "${t.libelle} : fait."
                version++
            } catch (x: CancellationException) { throw x } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : rien n'est parti. Réessaie, le geste ne sera pas compté deux fois."
                    else -> erreur = x.message
                }
            } finally { envoi = false }
        }
    }

    Text(c.titre, style = MaterialTheme.typography.titleLarge)
    Text(CeremoniesPersonnel.detail(c.copy(etat = etat)), color = MaterialTheme.colorScheme.onSurfaceVariant)
    val r = resultat
    if (r != null) {
        Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("cer-resultat")) { Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium) }
    }
    MessageErreur(erreur)

    Titre("Réponses des familles")
    Chargeur("cer-reponses-${c.id}-$version", modele::sessionPerdue, {
        Lecture(modele.client!!.reponsesCeremonie(c.id), false, System.currentTimeMillis())
    }) { rep, _ ->
        Text(CeremoniesPersonnel.resumeReponses(rep), Modifier.testTag("cer-reponses"))
        CeremoniesPersonnel.pointsDAttention(rep).forEach { Text(it, color = MaterialTheme.colorScheme.error) }
    }

    if (etat != "annulee") {
        Titre("Liste des élèves")
        Chargeur("cer-liste-${c.id}-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.listeCeremonie(c.id), false, System.currentTimeMillis())
        }) { l, _ ->
            Text(CeremoniesPersonnel.resumeListe(l), Modifier.testTag("cer-resume-liste"))
            l.lignes.forEach { x ->
                Text(CeremoniesPersonnel.nomComplet(x), Modifier.testTag("cer-eleve-${x.eleveId}"))
                HorizontalDivider()
            }
        }
    }

    CeremoniesPersonnel.transitions(etat).forEach { t ->
        Button(onClick = { confirmer = t }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cer-etat-${t.vers}")) { Text(t.libelle) }
    }
    if (CeremoniesPersonnel.transitions(etat).isEmpty()) {
        OutlinedButton(onClick = termine, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cer-fermer")) { Text("Retour aux cérémonies") }
    }

    val t = confirmer
    if (t != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = null },
            title = { Text(t.libelle) },
            text = { Text(t.confirmation) },
            confirmButton = { TextButton(enabled = !envoi, onClick = { confirmer = null; appliquer(t) }, modifier = Modifier.testTag("cer-confirmer")) { Text("Confirmer") } },
            dismissButton = { TextButton(onClick = { confirmer = null }) { Text("Annuler") } },
        )
    }
}

/** Écran du module (registre). */
val ecranCeremoniesPersonnel = EcranDeclare(CeremoniesPersonnel.MODULE) { m, _, _ -> EcranCeremoniesPersonnel(m) }
