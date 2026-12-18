package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Dossier d'assiduité vu par la famille (socle 12, AS9b). */
class DossierAssiduiteTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(DossierAssiduiteModule.DOSSIER_ASSIDUITE))
        assertFalse(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(DossierAssiduiteModule.DOSSIER_ASSIDUITE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(DossierAssiduiteModule.DOSSIER_ASSIDUITE))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun lecture_de_la_reponse_du_serveur_et_chronologie() {
        val json = Json { ignoreUnknownKeys = true }
        val d = json.decodeFromString(
            DossierAssiduiteFamille.serializer(),
            """{"eleve_id":"e1","eleve_prenom":"Léa","eleve_nom":"Martin","annee_scolaire":"2026-2027","evenements":[
              {"type":"entretien","type_libelle":"Entretien","libelle":"Rencontre avec la CPE","echeance":null,"jour":"2026-10-05"},
              {"type":"engagement","type_libelle":"Engagement","libelle":"Arriver à l'heure","echeance":"2026-10-20","jour":"2026-10-12"}]}""",
        )
        assertEquals("Léa · année 2026-2027", DossierAssiduite.titre(d))
        val l = DossierAssiduite.chronologie(d)
        assertEquals("Engagement", l.first().typeLibelle)
        assertEquals("12/10/2026 · Engagement : Arriver à l'heure (échéance 20/10/2026)", DossierAssiduite.ligne(l.first()))
        assertEquals("05/10/2026 · Entretien : Rencontre avec la CPE", DossierAssiduite.ligne(l.last()))
        assertEquals("pas une date", DossierAssiduite.date("pas une date"))
    }
}
