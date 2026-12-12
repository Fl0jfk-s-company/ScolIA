package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Autorisations
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MesAccordsSujet
import fr.scolia.mobile.core.MonAccord
import fr.scolia.mobile.core.deciderAccord
import fr.scolia.mobile.core.mesAccords
import fr.scolia.mobile.core.retirerAccord
import kotlinx.coroutines.launch

/**
 * Autorisations et consentements (socle 18) : la famille décide, usage par usage, pour chacun de ses enfants, et peut
 * retirer un accord donné. Jamais d'accord par défaut : chaque usage demande un choix explicite. Le serveur juge tout.
 * Aucune lecture ni écriture ne passe par le cache hors ligne (vie privée).
 */
@Composable
fun EcranAutorisations(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<Pair<MesAccordsSujet, MonAccord>?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val courant = ouvert
    if (courant != null) {
        EcranDecision(modele, courant.first, courant.second, retour = { ouvert = null; version++ })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Autorisations")
        Chargeur(version, modele::sessionPerdue, {
            Lecture(client.mesAccords(), false, System.currentTimeMillis())
        }) { sujets, _ ->
            val n = Autorisations.aDecider(sujets)
            if (n > 0) Text("$n choix à faire.", Modifier.testTag("autorisations-a-decider"), color = MaterialTheme.colorScheme.error)
            if (sujets.all { it.accords.isEmpty() }) Text("Aucune autorisation à donner.", Modifier.testTag("autorisations-vide"))
            sujets.filter { it.accords.isNotEmpty() }.forEach { s ->
                Text(s.prenom, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                s.accords.forEach { a ->
                    Card(Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(role = Role.Button) { ouvert = s to a }.testTag("accord-${a.objetCode}-${s.eleveId.orEmpty()}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(a.libelle, style = MaterialTheme.typography.titleMedium)
                            a.usages.forEach { Text("${it.libelle} : ${Autorisations.libelleUsage(it)}", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun EcranDecision(modele: AppModele, s: MesAccordsSujet, a: MonAccord, retour: () -> Unit) {
    val client = modele.client!!
    val choix = remember { mutableStateMapOf<String, Boolean>().apply { putAll(Autorisations.choixInitial(a)) } }
    var confirmer by remember { mutableStateOf(false) }
    var retirer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun lancer(retrait: Boolean) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                if (retrait) {
                    val c = Autorisations.corpsRetrait(a, s.eleveId)
                    modele.cles.executer(Autorisations.intentionRetirer(c)) { k -> client.retirerAccord(c, k) }
                } else {
                    val c = Autorisations.corps(a, s.eleveId, choix.toMap())
                    modele.cles.executer(Autorisations.intentionDecider(c)) { k -> client.deciderAccord(c, k) }
                }
                resultat = Autorisations.libelleResultat(retrait)
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                erreur = Autorisations.MESSAGE_COUPURE
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
                confirmer = false
                retirer = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Autorisations") }
        Titre(a.libelle)
        Text("Pour ${s.prenom}")
        val r = resultat
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("autorisation-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
            Button(onClick = retour, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour aux autorisations") }
            return@Column
        }
        if (a.texteProvisoire) Text("Ce texte est provisoire : l'établissement doit encore le confirmer.", color = MaterialTheme.colorScheme.error)
        if (a.texte.isNotBlank()) Text(a.texte, Modifier.testTag("accord-texte"))
        a.usages.forEach { u ->
            val accorde = choix[u.code]
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).toggleable(
                    value = accorde == true, role = Role.Switch, enabled = !envoi,
                    onValueChange = { choix[u.code] = it },
                ).testTag("usage-${u.code}"),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(u.libelle, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        when (accorde) { true -> "J'autorise"; false -> "Je n'autorise pas"; null -> "Choix à faire" },
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(checked = accorde == true, onCheckedChange = null)
            }
        }
        MessageErreur(erreur)
        Button(
            onClick = { confirmer = true },
            enabled = !envoi && Autorisations.complet(a, choix) && Autorisations.modifie(a, choix),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-enregistrer"),
        ) { Text("Enregistrer mon choix") }
        if (Autorisations.retraitPossible(a)) {
            OutlinedButton(onClick = { retirer = true }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-retirer")) {
                Text("Retirer mon accord")
            }
        }
    }

    if (confirmer || retirer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) { confirmer = false; retirer = false } },
            title = { Text(if (retirer) "Retirer votre accord ?" else "Enregistrer votre choix ?") },
            text = { Text("« ${a.libelle} » pour ${s.prenom}. L'établissement en sera informé.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("autorisation-confirmer"), onClick = { lancer(retirer) }) {
                    Text(if (retirer) "Retirer" else "Enregistrer")
                }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false; retirer = false }) { Text("Annuler") } },
        )
    }
}
