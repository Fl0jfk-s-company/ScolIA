package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.CampagneSpecialites
import fr.scolia.mobile.core.EleveSpecialites
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Specialites
import fr.scolia.mobile.core.choisirSpecialite
import fr.scolia.mobile.core.retirerSpecialite
import fr.scolia.mobile.core.specialites
import fr.scolia.mobile.core.validerSpecialites
import kotlinx.coroutines.launch

// Découverte des spécialités : l'élève, ou son responsable pour chaque enfant concerné, ajoute ou retire des créneaux puis
// valide. Le serveur juge tout ; un refus (complet, chevauchement, date passée) est affiché tel quel.

val ecranSpecialites = EcranDeclare(Specialites.MODULE) { m, _, _ -> EcranSpecialitesVue(m) }

@Composable
fun EcranSpecialitesVue(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun agir(action: suspend () -> Unit) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                action()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : le choix n'est pas parti."
                    else -> erreur = x.message
                }
            } finally {
                envoi = false
                version++
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Découverte des spécialités")
        MessageErreur(erreur)
        Chargeur("specialites-$version", modele::sessionPerdue, { Lecture(client.specialites(), false, System.currentTimeMillis()) }) { ecran, _ ->
            if (ecran.campagnes.isEmpty()) Text("Aucun choix n'est proposé pour le moment.")
            ecran.campagnes.forEach { c ->
                Text(c.titre, style = MaterialTheme.typography.titleMedium)
                if (c.description.isNotBlank()) Text(c.description)
                Text("De ${c.minChoix} à ${c.maxChoix} choix." + (c.limite?.let { " À faire avant le ${dateFr(it)} inclus." } ?: ""))
                if (!c.ouverte) Text("Les choix sont fermés.")
                c.eleves.forEach { e ->
                    ChoixEleve(c, e, envoi,
                        ajouter = { s -> agir { client.choisirSpecialite(e.eleveId, s) } },
                        retirer = { s -> agir { client.retirerSpecialite(e.eleveId, s) } },
                        valider = { v -> agir { client.validerSpecialites(c.id, e.eleveId, v) } },
                    )
                }
            }
        }
    }
}

@Composable
private fun ChoixEleve(
    c: CampagneSpecialites,
    e: EleveSpecialites,
    envoi: Boolean,
    ajouter: (String) -> Unit,
    retirer: (String) -> Unit,
    valider: (Boolean) -> Unit,
) {
    Text("${e.nom} (${e.classe}) : " + if (e.valide) "choix validés" else "à valider", style = MaterialTheme.typography.titleSmall)
    c.creneaux.filter { it.id in e.choisis }.forEach { s ->
        Text("Choisi : ${Specialites.libelle(s)}")
        if (c.ouverte && !e.valide) {
            OutlinedButton(onClick = { retirer(s.id) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("spe-retirer-${s.id}")) { Text("Retirer ${s.specialite}") }
        }
    }
    Specialites.proposables(c, e).forEach { s ->
        OutlinedButton(onClick = { ajouter(s.id) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("spe-ajouter-${e.eleveId}-${s.id}")) {
            Text("Ajouter ${Specialites.libelle(s)} (${Specialites.places(s)})")
        }
    }
    if (Specialites.validable(c, e)) {
        Button(onClick = { valider(true) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("spe-valider-${e.eleveId}")) { Text("Valider les choix") }
    }
    if (c.ouverte && e.valide) {
        OutlinedButton(onClick = { valider(false) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("spe-rouvrir-${e.eleveId}")) { Text("Modifier mes choix") }
    }
}
