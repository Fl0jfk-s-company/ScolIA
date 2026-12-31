package fr.scolia.mobile.app.ecrans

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
import androidx.compose.runtime.mutableLongStateOf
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
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.EnvoiInfirmerie
import fr.scolia.mobile.core.EnvoiInfirmerieBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.envoyerInfirmerie
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.mesEnvoisInfirmerie
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Envoyer à l'infirmerie » (une ligne dans [RegistreEcrans]). */
val ecranEnvoiInfirmerie = EcranDeclare(EnvoiInfirmerie.MODULE) { m, _, _ -> EcranEnvoiInfirmerie(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Santé (socle 34, S2) : envoyer un élève à l'infirmerie en quelques gestes et suivre mes envois (billet de retour).
 * Aucun motif n'est demandé : donnée de santé. Le serveur juge (droit sur l'élève, infirmerie ouverte, élève pas déjà
 * pris en charge) et son refus s'affiche tel quel. Lecture directe, aucune copie hors ligne ; envoi après confirmation.
 */
@Composable
fun EcranEnvoiInfirmerie(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var decalage by remember { mutableLongStateOf(0L) }
    var choisi by remember { mutableStateOf<EleveLigne?>(null) }
    var urgent by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Envoyer à l'infirmerie")
        CarteInfirmerie(modele)
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("infirmerie-info")) { Text(it, Modifier.padding(16.dp)) }
        }
        MessageErreur(erreur)
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Nom ou prénom de l'élève") },
            singleLine = true,
            isError = !FicheEleve.termeRecevable(saisie),
            supportingText = { if (!FicheEleve.termeRecevable(saisie)) Text("Au moins deux caractères.") },
            modifier = Modifier.fillMaxWidth().testTag("infirmerie-recherche"),
        )
        Button(
            onClick = { if (FicheEleve.termeRecevable(saisie)) { terme = saisie.trim(); decalage = 0 } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("infirmerie-chercher"),
        ) { Text("Rechercher") }
        Chargeur("infirmerie-eleves|$terme|$decalage", modele::sessionPerdue, {
            directe(
                try {
                    client.listerEleves(terme, decalage)
                } catch (e: ErreurApi.Interdit) {
                    EleveListe()
                },
            )
        }) { l, _ ->
            Text(FicheEleve.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.eleves.forEach { e ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) { Ligne(FicheEleve.nomComplet(e), e.classe) }
                    OutlinedButton(
                        onClick = { erreur = null; info = null; urgent = false; choisi = e },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("infirmerie-envoyer-${e.id}"),
                    ) { Text("Envoyer") }
                }
                HorizontalDivider()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (l.decalage > 0) OutlinedButton(onClick = { decalage = maxOf(0L, decalage - FicheEleve.PAGE) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Précédents") }
                if (FicheEleve.encore(l)) OutlinedButton(onClick = { decalage += FicheEleve.PAGE }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Suivants") }
            }
        }
        Titre("Mes envois")
        Chargeur("infirmerie-envois#$version", modele::sessionPerdue, { directe(EnvoiInfirmerie.ordonner(client.mesEnvoisInfirmerie())) }) { l, recharger ->
            if (l.isEmpty()) Text("Aucun envoi récent.")
            l.forEach { e ->
                Ligne("${e.eleveNom} : ${EnvoiInfirmerie.libelleStatut(e.statut)}", EnvoiInfirmerie.detail(e))
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }

    choisi?.let { e ->
        val nom = FicheEleve.nomComplet(e)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choisi = null },
            title = { Text(EnvoiInfirmerie.question(nom, urgent)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Aucun motif n'est demandé : l'infirmerie accueille l'élève. Vous retrouvez son billet de retour dans « Mes envois ».")
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Switch(checked = urgent, onCheckedChange = { urgent = it }, modifier = Modifier.testTag("infirmerie-urgent"))
                        Text("Urgent", Modifier.padding(start = 8.dp))
                    }
                    if (urgent) Text(EnvoiInfirmerie.MESSAGE_URGENT, style = MaterialTheme.typography.bodySmall)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("infirmerie-confirmer"),
                    onClick = {
                        envoi = true
                        val corps = EnvoiInfirmerieBody(e.id, urgent)
                        portee.launch {
                            erreur = null
                            try {
                                val r = modele.cles.executer(EnvoiInfirmerie.intention(corps)) { k -> client.envoyerInfirmerie(corps, k) }
                                info = EnvoiInfirmerie.info(r)
                                version++
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: ErreurApi.HorsLigne) {
                                erreur = EnvoiInfirmerie.MESSAGE_COUPURE
                                version++
                            } catch (x: Exception) {
                                // « Infirmerie fermée », « déjà envoyé », module non activé : message du serveur, puis état relu.
                                erreur = x.message
                                version++
                            } finally {
                                envoi = false
                                choisi = null
                            }
                        }
                    },
                ) { Text("Envoyer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choisi = null }) { Text("Annuler") } },
        )
    }
}
