package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SortieDemande
import fr.scolia.mobile.core.demanderSortie
import fr.scolia.mobile.core.demandesSortie
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import fr.scolia.mobile.core.PassageCarteBody
import fr.scolia.mobile.core.ChoixSortieBody
import fr.scolia.mobile.core.ControleSortie
import fr.scolia.mobile.core.VerdictPortail
import fr.scolia.mobile.core.annulerDemandeSortie
import fr.scolia.mobile.core.choixSortie
import fr.scolia.mobile.core.controlerCarte
import fr.scolia.mobile.core.enregistrerChoixSortie

val ecranSortieDemande = EcranDeclare(SortieDemande.MODULE) { m, _, _ -> EcranSortieDemande(m) }

private fun <T> lue(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Famille : demander une sortie exceptionnelle et suivre la réponse (socle 14, AS3). */
@Composable
fun EcranSortieDemande(modele: AppModele) {
    val client = modele.client!!
    var enfant by remember { mutableStateOf<EnfantFamille?>(null) }
    var jour by remember { mutableStateOf("") }
    var creneau by remember { mutableStateOf("midi") }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Sortie exceptionnelle")
        MessageErreur(erreur)
        Chargeur("sortie-enfants", modele::sessionPerdue, { lue(client.mesEnfants().filter { it.peutAutoriserSorties }) }) { l, _ ->
            if (l.isEmpty()) Text("Aucun enfant pour qui vous pouvez autoriser une sortie.")
            l.forEach { e ->
                OutlinedButton(onClick = { enfant = e }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text((if (enfant?.id == e.id) "✓ " else "") + e.nomComplet)
                }
            }
        }
        val choisi = enfant ?: return@Column
        OptionsSortie(modele, choisi.id)
        OutlinedTextField(jour, { jour = it }, label = { Text("Jour (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("sortie-jour"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SortieDemande.CRENEAUX.forEach { c ->
                OutlinedButton(onClick = { creneau = c }, modifier = Modifier.heightIn(min = 48.dp)) { Text((if (creneau == c) "✓ " else "") + SortieDemande.libelleCreneau(c)) }
            }
        }
        OutlinedTextField(motif, { motif = it }, label = { Text("Motif") }, modifier = Modifier.fillMaxWidth().testTag("sortie-motif"))
        val corps = SortieDemande.corps(jour, creneau, motif)
        Button(
            enabled = corps != null && !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sortie-envoyer"),
            onClick = {
                val b = corps ?: return@Button
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        modele.cles.executer(SortieDemande.intention(choisi.id, b)) { k -> client.demanderSortie(choisi.id, b, k) }
                        motif = ""
                        version++
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        erreur = e.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Envoyer la demande") }
        Chargeur("sortie-demandes|${choisi.id}|$version", modele::sessionPerdue, { lue(client.demandesSortie(choisi.id)) }) { l, _ ->
            if (l.isEmpty()) Text("Aucune demande pour le moment.")
            l.forEach { d ->
                Ligne("${d.jour} · ${SortieDemande.libelleCreneau(d.creneau)} · ${SortieDemande.libelleStatut(d.statut)}", listOf(d.motif, d.decisionNote).filter { it.isNotBlank() }.joinToString(" — "))
                if (d.statut != "refusee" && d.jour >= java.time.LocalDate.now().toString()) {
                    TextButton(
                        onClick = {
                            portee.launch {
                                erreur = null
                                try {
                                    client.annulerDemandeSortie(choisi.id, d.id)
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    erreur = e.message
                                }
                            }
                        },
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text("Annuler cette demande") }
                }
                HorizontalDivider()
            }
        }
    }
}

/** Options de sortie permanentes (AS2) : cases limitées à ce que les règles permettent. */
@Composable
private fun OptionsSortie(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var message by remember(eleveId) { mutableStateOf<String?>(null) }
    var version by remember(eleveId) { mutableStateOf(0) }
    Titre("Sorties autorisées")
    message?.let { Text(it) }
    Chargeur("sortie-choix|$eleveId|$version", modele::sessionPerdue, { lue(client.choixSortie(eleveId)) }) { c, _ ->
        if (c.interdit) {
            Text("Les sorties sont interdites par l'établissement pour cet élève.")
        } else if (!c.modifiable) {
            Text("Ces options se choisissent par un responsable autorisé.")
        } else {
            var matin by remember(c) { mutableStateOf(c.matin) }
            var midi by remember(c) { mutableStateOf(c.midi) }
            var soir by remember(c) { mutableStateOf(c.soir) }
            if (!c.saisi) Text("Aucun choix enregistré : rien n'est ouvert pour le moment.")
            Column {
                if (c.permisMatin) Case("Quitter après le dernier cours du matin", matin) { matin = it }
                if (c.permisMidi) Case("Sortir le midi", midi) { midi = it }
                if (c.permisSoir) Case("Quitter après le dernier cours de la journée", soir) { soir = it }
                if (!c.permisMatin && !c.permisMidi && !c.permisSoir) Text("Le règlement ne laisse aucun choix pour ce niveau.")
            }
            Button(
                onClick = {
                    portee.launch {
                        try {
                            client.enregistrerChoixSortie(eleveId, ChoixSortieBody(matin, midi, soir))
                            message = "Choix enregistré."
                            version++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            message = e.message
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sortie-choix-enregistrer"),
            ) { Text("Enregistrer mes choix") }
        }
    }
}

@Composable
private fun Case(libelle: String, coche: Boolean, changer: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(value = coche, role = Role.Checkbox, onValueChange = changer), verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked = coche, onCheckedChange = null)
        Text(libelle, Modifier.padding(start = 8.dp))
    }
}

val ecranControleSortie = EcranDeclare(ControleSortie.MODULE) { m, _, _ -> EcranControleSortie(m) }

/** Contrôle au portail par le numéro de carte (lecteur ou saisie) : le serveur rend le verdict (AS5). */
@Composable
fun EcranControleSortie(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var numero by remember { mutableStateOf("") }
    var creneau by remember { mutableStateOf("midi") }
    var verdict by remember { mutableStateOf<VerdictPortail?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Contrôle au portail")
        MessageErreur(erreur)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SortieDemande.CRENEAUX.forEach { c ->
                OutlinedButton(onClick = { creneau = c }, modifier = Modifier.heightIn(min = 48.dp)) { Text((if (creneau == c) "✓ " else "") + SortieDemande.libelleCreneau(c)) }
            }
        }
        OutlinedTextField(numero, { numero = it.take(64) }, label = { Text("Numéro de carte") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("portail-numero"))
        Button(
            enabled = !envoi && numero.isNotBlank(),
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("portail-controler"),
            onClick = {
                envoi = true
                val b = PassageCarteBody(numero.trim(), creneau)
                portee.launch {
                    erreur = null
                    verdict = null
                    try {
                        verdict = client.controlerCarte(b)
                        numero = ""
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: ErreurApi.HorsLigne) {
                        erreur = "Pas de réseau : contrôlez sur la liste papier de la vie scolaire."
                    } catch (e: Exception) {
                        erreur = e.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Contrôler") }
        verdict?.let { v ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Assertive }.testTag("portail-verdict")) {
                Column(Modifier.padding(16.dp)) {
                    Text(ControleSortie.titre(v), style = MaterialTheme.typography.titleLarge)
                    if (v.motif.isNotBlank()) Text(v.motif)
                }
            }
        }
    }
}
