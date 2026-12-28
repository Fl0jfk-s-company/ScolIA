package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Collegues
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FcClasse
import fr.scolia.mobile.core.FcDetail
import fr.scolia.mobile.core.FcMessage
import fr.scolia.mobile.core.FcNouveauMessage
import fr.scolia.mobile.core.FcOuvrirBody
import fr.scolia.mobile.core.FilsClasse
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.fcClasserSignalements
import fr.scolia.mobile.core.fcClore
import fr.scolia.mobile.core.fcDetail
import fr.scolia.mobile.core.fcEcrire
import fr.scolia.mobile.core.fcFils
import fr.scolia.mobile.core.fcMarquerLu
import fr.scolia.mobile.core.fcMessages
import fr.scolia.mobile.core.fcOuvrables
import fr.scolia.mobile.core.fcOuvrir
import fr.scolia.mobile.core.fcPresence
import fr.scolia.mobile.core.fcReponses
import fr.scolia.mobile.core.fcRetirer
import fr.scolia.mobile.core.fcSignaler
import fr.scolia.mobile.core.fcSourdine
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.UUID

/** Déclaration de l'écran « Fils de classe » (une ligne dans [RegistreEcrans]). */
val ecranFilsClasse = EcranDeclare(FilsClasse.MODULE) { m, c, _ -> EcranFilsClasse(m, c.me.role != "eleve") }

/** Exécute un geste et traduit les erreurs ; `false` : il n'a pas abouti (le message est passé à `surErreur`). */
private suspend fun gesteFil(modele: AppModele, surErreur: (String) -> Unit, bloc: suspend () -> Unit): Boolean =
    try {
        bloc()
        true
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        false
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
        false
    } catch (e: CancellationException) {
        throw e
    } catch (e: ErreurApi.HorsLigne) {
        surErreur(FilsClasse.MESSAGE_COUPURE)
        false
    } catch (e: Exception) {
        surErreur(e.message ?: "Le geste n'a pas pu être enregistré.")
        false
    }

/** Liste des fils, ouverture par un adulte, fil (réponse, modération, sourdine, sortie). Rien n'est gardé hors ligne. */
@Composable
fun EcranFilsClasse(modele: AppModele, personnel: Boolean) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<String?>(null) }
    var creation by remember { mutableStateOf(false) }
    var version by remember { mutableIntStateOf(0) }
    val retour: () -> Unit = {
        ouvert = null
        creation = false
        version++
    }
    BackHandler(enabled = ouvert != null || creation) { retour() }
    val fil = ouvert
    when {
        fil != null -> FilDeClasse(modele, fil, retour)
        creation -> OuvrirFilDeClasse(modele, retour) { ouvert = it; creation = false }
        else -> Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Titre("Fils de classe")
            if (personnel) {
                Button(onClick = { creation = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("fc-ouvrir")) { Text("Ouvrir un fil") }
            }
            Chargeur("fc-liste-$version", modele::sessionPerdue, { Lecture(client.fcFils(), false, System.currentTimeMillis()) }) { liste, recharger ->
                if (liste.isEmpty()) Text("Aucun fil de classe pour le moment.")
                liste.forEach { f ->
                    Ligne(
                        f.titre, FilsClasse.detailFil(f), Collegues.libelleNonLus(f.nonLus),
                        Modifier.clickable(role = Role.Button) { ouvert = f.id }.testTag("fc-fil-${f.id}"),
                    )
                    HorizontalDivider()
                }
                TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            }
        }
    }
}

@Composable
private fun OuvrirFilDeClasse(modele: AppModele, retour: () -> Unit, ouvrir: (String) -> Unit) {
    val client = modele.client!!
    var classe by remember { mutableStateOf<FcClasse?>(null) }
    var nature by remember { mutableStateOf("classe") }
    var titre by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Fils de classe") }
        Titre("Ouvrir un fil")
        Chargeur("fc-ouvrables", modele::sessionPerdue, { Lecture(client.fcOuvrables(), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune classe pour laquelle vous pouvez ouvrir un fil.")
            liste.forEach { c ->
                FilterChip(
                    selected = classe?.classeId == c.classeId, onClick = { classe = c }, label = { Text(c.libelle) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("fc-classe-${c.classeId}"),
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = nature == "classe", onClick = { nature = "classe" }, label = { Text("Toute la classe") }, modifier = Modifier.heightIn(min = 48.dp))
            FilterChip(selected = nature == "delegues", onClick = { nature = "delegues" }, label = { Text("Les délégués") }, modifier = Modifier.heightIn(min = 48.dp))
        }
        val choisie = classe
        val existant = choisie?.let { if (nature == "delegues") it.filDeleguesId else it.filClasseId }
        if (existant != null) {
            TextButton(onClick = { ouvrir(existant) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Ce fil est déjà ouvert : y aller") }
        } else if (choisie != null && nature == "delegues" && choisie.delegues == 0L) {
            Text("Aucun délégué enregistré pour cette classe : seuls les adultes liront le fil.")
        }
        OutlinedTextField(titre, { titre = it }, label = { Text("Titre (facultatif)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(message, { message = it }, label = { Text("Premier message") }, modifier = Modifier.fillMaxWidth().testTag("fc-premier"))
        MessageErreur(erreur)
        Button(
            enabled = !envoi && choisie != null && existant == null,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fc-creer"),
            onClick = {
                val probleme = FilsClasse.erreurMessage(message)
                if (probleme != null) {
                    erreur = probleme
                } else if (choisie != null) {
                    envoi = true
                    erreur = null
                    val corps = FcOuvrirBody(choisie.classeId, nature, titre.trim(), message.trim())
                    portee.launch {
                        gesteFil(modele, { erreur = it }) {
                            ouvrir(modele.cles.executer("fil-classe-ouvrir:$corps") { k -> client.fcOuvrir(corps, k) }.id)
                        }
                        envoi = false
                    }
                }
            },
        ) { Text("Ouvrir et envoyer") }
    }
}

@Composable
private fun FilDeClasse(modele: AppModele, id: String, retour: () -> Unit) {
    val client = modele.client!!
    val cycle = LocalLifecycleOwner.current
    val portee = rememberCoroutineScope()
    var detail by remember { mutableStateOf<FcDetail?>(null) }
    var messages by remember { mutableStateOf<List<FcMessage>>(emptyList()) }
    var releve by remember { mutableIntStateOf(0) }
    var erreurLecture by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var texte by remember { mutableStateOf("") }
    var cle by remember { mutableStateOf(UUID.randomUUID().toString()) }
    var envoi by remember { mutableStateOf(false) }
    var signaler by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(releve) {
        cycle.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                gesteFil(modele, { erreurLecture = it }) {
                    val d = client.fcDetail(id)
                    detail = d
                    messages = if (d.fil.quitte) emptyList() else client.fcMessages(id).also { client.fcMarquerLu(id) }
                    erreurLecture = null
                }
                delay(FilsClasse.RAFRAICHIR_MS)
            }
        }
    }
    fun agir(bloc: suspend () -> Unit) {
        envoi = true
        erreur = null
        portee.launch {
            gesteFil(modele, { erreur = it }, bloc)
            envoi = false
            releve++
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Fils de classe") }
        MessageErreur(erreurLecture)
        val d = detail ?: return@Column
        Titre(d.fil.titre)
        Text("${FilsClasse.libelleNature(d.fil.nature)} ${d.fil.classe} · animé par ${d.fil.animateur}", style = MaterialTheme.typography.bodySmall)
        Text(d.mention, style = MaterialTheme.typography.bodySmall)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { agir { client.fcSourdine(id, !d.fil.muet) } }, enabled = !envoi) { Text(if (d.fil.muet) "Réactiver les avis" else "Sourdine") }
            if (d.peutQuitter) {
                TextButton(onClick = { agir { client.fcPresence(id, !d.fil.quitte) } }, enabled = !envoi) { Text(if (d.fil.quitte) "Revenir" else "Quitter le fil") }
            }
        }
        if (d.peutModerer && !d.fil.clos) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { agir { client.fcReponses(id, !d.fil.reponsesOuvertes) } }, enabled = !envoi) {
                    Text(if (d.fil.reponsesOuvertes) "Lecture seule" else "Autoriser les réponses")
                }
                TextButton(onClick = { agir { client.fcClore(id) } }, enabled = !envoi) { Text("Clore le fil") }
            }
        }
        messages.forEach { m ->
            Card(Modifier.fillMaxWidth().testTag("fc-message-${m.id}")) {
                Column(Modifier.padding(12.dp)) {
                    Text(
                        "${m.auteur}${if (m.auteurEleve) " (élève)" else ""} · ${Collegues.quand(m.creeLe)}",
                        style = MaterialTheme.typography.labelMedium,
                    )
                    Text(FilsClasse.texte(m))
                    if (m.signalements.isNotEmpty()) {
                        Text("Signalé : " + m.signalements.joinToString(", ") { FilsClasse.libelleMotif(it) }, color = MaterialTheme.colorScheme.error)
                        TextButton(onClick = { agir { client.fcClasserSignalements(m.id) } }, enabled = !envoi) { Text(if (m.retire) "Classer le signalement" else "Laisser le message") }
                    }
                    Row {
                        if (!m.retire && (d.peutModerer || m.deMoi)) {
                            TextButton(onClick = { agir { client.fcRetirer(m.id) } }, enabled = !envoi) { Text("Retirer") }
                        }
                        if (!m.retire && !m.deMoi) {
                            TextButton(onClick = { signaler = if (signaler == m.id) null else m.id }, enabled = !envoi) { Text("Signaler") }
                        }
                    }
                    if (signaler == m.id) {
                        FilsClasse.MOTIFS.forEach { (code, libelle) ->
                            TextButton(onClick = { signaler = null; agir { client.fcSignaler(m.id, code) } }, enabled = !envoi) { Text(libelle) }
                        }
                    }
                }
            }
        }
        MessageErreur(erreur)
        if (d.raisonLectureSeule != null) {
            Text(d.raisonLectureSeule!!)
        } else {
            OutlinedTextField(texte, { texte = it }, label = { Text("Votre message") }, modifier = Modifier.fillMaxWidth().testTag("fc-texte"))
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fc-envoyer"),
                onClick = {
                    val probleme = FilsClasse.erreurMessage(texte)
                    if (probleme != null) {
                        erreur = probleme
                    } else {
                        val corps = FcNouveauMessage(cle, texte.trim())
                        agir {
                            modele.cles.executer(FilsClasse.intentionEnvoi(id, corps.corps)) { k -> client.fcEcrire(id, corps, k) }
                            texte = ""
                            cle = UUID.randomUUID().toString()
                        }
                    }
                },
            ) { Text("Envoyer") }
        }
    }
}
