package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** « Appeler la famille » depuis la fiche élève (socle 4, A11). */
class AppelFamilleTest {
    @Test
    fun joignables_decodes_avec_les_deux_numeros() = runTest {
        val json = """{"motif":"absence","date":"2027-03-08","eleve_majeur":false,"foyer_du_jour_connu":true,"contacts":[{"rang":1,"groupe":"foyer_du_jour","personne_id":"p","nom":"Jean Roy","relation":"père","telephone":"06 00 00 00 01","telephone_2":"06 00 00 00 02","langue":null,"mentions":[],"plages":[]}],"a_ne_pas_appeler":[{"nom":"X","raison":"interdiction"}],"responsables_fermes":false,"contacts_urgence_fermes":true}"""
        val s = FauxServeur(mapOf("GET /dossier/eleves/e/joignables?motif=absence" to ReponseHttp(200, json)))
        val j = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }).joignables("e", AppelFamille.ABSENCE)
        assertEquals(listOf("06 00 00 00 01", "06 00 00 00 02"), AppelFamille.numeros(j.contacts.single()))
        assertEquals("père · Foyer du jour", AppelFamille.detail(j.contacts.single()))
        assertEquals(1, AppelFamille.avertissements(j).size)
        assertTrue(j.aNePasAppeler.isNotEmpty())
    }
}
